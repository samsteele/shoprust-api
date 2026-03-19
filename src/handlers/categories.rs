use axum::{
    extract::{Path, Query, State},
    Json,
};
use sqlx::PgPool;
use std::collections::HashMap;

use crate::errors::{AppError, Result};
use crate::models::category::{Category, CategoryWithChildren, CategoryWithCount, CreateCategoryRequest, UpdateCategoryRequest};
use crate::models::product::{Product, ProductResponse};
use crate::utils::to_slug;

fn build_hierarchy(cats: Vec<Category>) -> Vec<CategoryWithChildren> {
    let mut roots: Vec<CategoryWithChildren> = vec![];
    let mut children_map: std::collections::HashMap<i64, Vec<CategoryWithChildren>> = std::collections::HashMap::new();

    for cat in cats {
        let cwc = CategoryWithChildren::from_category(cat.clone());
        if let Some(pid) = cat.parent_id {
            children_map.entry(pid).or_default().push(cwc);
        } else {
            roots.push(cwc);
        }
    }

    fn attach_children(
        node: &mut CategoryWithChildren,
        map: &mut std::collections::HashMap<i64, Vec<CategoryWithChildren>>,
    ) {
        if let Some(children) = map.remove(&node.id) {
            node.children = children;
            for child in &mut node.children {
                attach_children(child, map);
            }
        }
    }

    for root in &mut roots {
        attach_children(root, &mut children_map);
    }

    roots
}

pub async fn list_categories(
    State(pool): State<PgPool>,
) -> Result<Json<Vec<CategoryWithChildren>>> {
    let cats = sqlx::query_as::<_, Category>(
        "SELECT id, name, slug, description, parent_id, position, created_at FROM categories ORDER BY position ASC, id ASC"
    )
    .fetch_all(&pool)
    .await?;

    let hierarchy = build_hierarchy(cats);
    Ok(Json(hierarchy))
}

pub async fn get_category_by_slug(
    State(pool): State<PgPool>,
    Path(slug): Path<String>,
) -> Result<Json<serde_json::Value>> {
    let cat = sqlx::query_as::<_, Category>(
        "SELECT id, name, slug, description, parent_id, position, created_at FROM categories WHERE slug = $1"
    )
    .bind(&slug)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Category '{}' not found", slug)))?;

    let products = sqlx::query_as::<_, Product>(
        "WITH RECURSIVE subcats(id) AS (
            SELECT id FROM categories WHERE id = $1
            UNION ALL
            SELECT c.id FROM categories c INNER JOIN subcats s ON c.parent_id = s.id
        )
        SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, images, attributes,
               featured, active, created_at, updated_at
        FROM products WHERE category_id IN (SELECT id FROM subcats) AND active = TRUE ORDER BY id DESC"
    )
    .bind(cat.id)
    .fetch_all(&pool)
    .await?;

    let product_responses: Vec<ProductResponse> = products.into_iter().map(ProductResponse::from_product).collect();

    Ok(Json(serde_json::json!({
        "category": cat,
        "products": product_responses
    })))
}

pub async fn get_category_products(
    State(pool): State<PgPool>,
    Path(slug): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>> {
    let cat = sqlx::query_as::<_, Category>(
        "SELECT id, name, slug, description, parent_id, position, created_at FROM categories WHERE slug = $1"
    )
    .bind(&slug)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Category '{}' not found", slug)))?;

    let page: i64 = params.get("page").and_then(|v| v.parse().ok()).unwrap_or(1);
    let per_page: i64 = params.get("per_page").and_then(|v| v.parse().ok()).unwrap_or(12);
    let min_price: Option<f64> = params.get("min_price").and_then(|v| v.parse().ok());
    let max_price: Option<f64> = params.get("max_price").and_then(|v| v.parse().ok());
    let search: Option<String> = params.get("search").cloned();
    let sort = params.get("sort").cloned().unwrap_or_else(|| "id_desc".to_string());

    let mut attribute_filters: HashMap<String, Vec<String>> = HashMap::new();
    for (key, val) in &params {
        if key.starts_with("attributes[") && key.ends_with(']') {
            let attr_key = &key[11..key.len() - 1];
            let values: Vec<String> = val.split(',')
                .map(|s| s.trim().to_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            if !values.is_empty() {
                attribute_filters.insert(attr_key.to_string(), values);
            }
        }
    }

    // Get all descendant category IDs via recursive CTE
    let category_ids: Vec<i64> = sqlx::query_scalar(
        "WITH RECURSIVE subcats(id) AS (
            SELECT id FROM categories WHERE id = $1
            UNION ALL
            SELECT c.id FROM categories c INNER JOIN subcats s ON c.parent_id = s.id
        ) SELECT id FROM subcats"
    )
    .bind(cat.id)
    .fetch_all(&pool)
    .await?;

    // Embed category IDs directly (they come from DB, not user input)
    let cat_id_list = category_ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",");

    let mut conditions: Vec<String> = vec![
        "active = TRUE".to_string(),
        format!("category_id IN ({})", cat_id_list),
    ];
    let mut args: Vec<String> = vec![];
    let mut param_idx: i64 = 1;

    if let Some(min) = min_price {
        conditions.push(format!("price >= ${}::float8", param_idx));
        args.push(min.to_string());
        param_idx += 1;
    }
    if let Some(max) = max_price {
        conditions.push(format!("price <= ${}::float8", param_idx));
        args.push(max.to_string());
        param_idx += 1;
    }
    if let Some(ref q) = search {
        conditions.push(format!("(name ILIKE ${} OR description ILIKE ${})", param_idx, param_idx + 1));
        let pattern = format!("%{}%", q);
        args.push(pattern.clone());
        args.push(pattern);
        param_idx += 2;
    }

    // Attribute filters using PostgreSQL jsonb operators
    for (attr_key, allowed_vals) in &attribute_filters {
        // Reject keys that aren't simple identifiers to prevent SQL injection
        if !attr_key.chars().all(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let ph = allowed_vals
            .iter()
            .enumerate()
            .map(|(i, _)| format!("${}", param_idx + i as i64))
            .collect::<Vec<_>>()
            .join(",");
        conditions.push(format!(
            "(EXISTS (SELECT 1 FROM jsonb_array_elements_text((attributes::jsonb)->'{attr_key}') AS val WHERE lower(val) IN ({ph})) \
             OR lower((attributes::jsonb)->>'{attr_key}') IN ({ph}))"
        ));
        for v in allowed_vals {
            args.push(v.clone());
            param_idx += 1;
        }
    }

    let where_clause = conditions.join(" AND ");
    let order_clause = match sort.as_str() {
        "price_asc" => "price ASC",
        "price_desc" => "price DESC",
        "name_asc" => "name ASC",
        "name_desc" => "name DESC",
        _ => "id DESC",
    };

    let count_sql = format!("SELECT COUNT(*) FROM products WHERE {}", where_clause);
    let select_sql = format!(
        "SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, images, attributes, \
         featured, active, created_at, updated_at \
         FROM products WHERE {} ORDER BY {} LIMIT ${}::bigint OFFSET ${}::bigint",
        where_clause, order_clause, param_idx, param_idx + 1
    );

    let mut count_query = sqlx::query_scalar::<_, i64>(&count_sql);
    for a in &args { count_query = count_query.bind(a); }
    let total: i64 = count_query.fetch_one(&pool).await?;

    let offset = (page - 1) * per_page;
    let mut select_query = sqlx::query_as::<_, Product>(&select_sql);
    for a in &args { select_query = select_query.bind(a); }
    select_query = select_query.bind(per_page.to_string()).bind(offset.to_string());

    let products = select_query.fetch_all(&pool).await?;
    let results: Vec<ProductResponse> = products.into_iter().map(ProductResponse::from_product).collect();

    let total_pages = (total as f64 / per_page as f64).ceil() as i64;

    Ok(Json(serde_json::json!({
        "products": results,
        "pagination": { "page": page, "per_page": per_page, "total": total, "total_pages": total_pages },
        "category": cat
    })))
}

pub async fn admin_list_categories(
    State(pool): State<PgPool>,
) -> Result<Json<Vec<CategoryWithCount>>> {
    let cats = sqlx::query_as::<_, CategoryWithCount>(
        "SELECT c.id, c.name, c.slug, c.description, c.parent_id, c.position, c.created_at, \
         COUNT(p.id) as products_count \
         FROM categories c LEFT JOIN products p ON p.category_id = c.id \
         GROUP BY c.id ORDER BY c.position ASC, c.id ASC"
    )
    .fetch_all(&pool)
    .await?;
    Ok(Json(cats))
}

pub async fn admin_create_category(
    State(pool): State<PgPool>,
    Json(req): Json<CreateCategoryRequest>,
) -> Result<Json<Category>> {
    let slug = req.slug.unwrap_or_else(|| to_slug(&req.name));
    let position = req.position.unwrap_or(0);

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (name, slug, description, parent_id, position) \
         VALUES ($1, $2, $3, $4, $5) RETURNING id"
    )
    .bind(&req.name)
    .bind(&slug)
    .bind(&req.description)
    .bind(req.parent_id)
    .bind(position)
    .fetch_one(&pool)
    .await?;

    let cat = sqlx::query_as::<_, Category>(
        "SELECT id, name, slug, description, parent_id, position, created_at FROM categories WHERE id = $1"
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(cat))
}

pub async fn admin_update_category(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateCategoryRequest>,
) -> Result<Json<Category>> {
    let existing = sqlx::query_as::<_, Category>(
        "SELECT id, name, slug, description, parent_id, position, created_at FROM categories WHERE id = $1"
    )
    .bind(id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Category {} not found", id)))?;

    let name = req.name.unwrap_or(existing.name);
    let slug = req.slug.unwrap_or(existing.slug);
    let description = req.description.or(existing.description);
    let parent_id = req.parent_id.or(existing.parent_id);
    let position = req.position.unwrap_or(existing.position);

    sqlx::query(
        "UPDATE categories SET name = $1, slug = $2, description = $3, parent_id = $4, position = $5 WHERE id = $6"
    )
    .bind(&name)
    .bind(&slug)
    .bind(&description)
    .bind(parent_id)
    .bind(position)
    .bind(id)
    .execute(&pool)
    .await?;

    let cat = sqlx::query_as::<_, Category>(
        "SELECT id, name, slug, description, parent_id, position, created_at FROM categories WHERE id = $1"
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(cat))
}

pub async fn admin_delete_category(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    let result = sqlx::query("DELETE FROM categories WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Category {} not found", id)));
    }

    Ok(Json(serde_json::json!({ "message": "Category deleted" })))
}
