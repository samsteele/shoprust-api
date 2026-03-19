use axum::{
    extract::{Path, Query, State},
    Json,
};
use sqlx::PgPool;
use std::collections::HashMap;

use crate::errors::{AppError, Result};
use crate::models::product::{
    CreateProductRequest, Product, ProductResponse, UpdateProductRequest,
};
use crate::utils::to_slug;

pub async fn list_products(
    State(pool): State<PgPool>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>> {
    let category_id: Option<i64> = params.get("category_id").and_then(|v| v.parse().ok());
    let min_price: Option<f64> = params.get("min_price").and_then(|v| v.parse().ok());
    let max_price: Option<f64> = params.get("max_price").and_then(|v| v.parse().ok());
    let search: Option<String> = params.get("q").or_else(|| params.get("search")).cloned();
    let page: i64 = params.get("page").and_then(|v| v.parse().ok()).unwrap_or(1);
    let per_page: i64 = params.get("per_page").and_then(|v| v.parse().ok()).unwrap_or(20);
    let sort = params.get("sort").cloned().unwrap_or_else(|| "id_desc".to_string());
    let featured: Option<bool> = params.get("featured").and_then(|v| v.parse().ok());

    let mut conditions: Vec<String> = vec!["active = TRUE".to_string()];
    let mut args: Vec<String> = vec![];
    let mut param_idx: i64 = 1;

    if let Some(cid) = category_id {
        conditions.push(format!("category_id = ${}::bigint", param_idx));
        args.push(cid.to_string());
        param_idx += 1;
    }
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
    if let Some(f) = featured {
        conditions.push(format!("featured = {}", if f { "TRUE" } else { "FALSE" }));
    }

    let search_terms: Vec<String> = search
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .map(|w| format!("%{}%", w.to_lowercase()))
        .collect();
    for term in &search_terms {
        conditions.push(format!(
            "(lower(name) LIKE ${} OR lower(description) LIKE ${})",
            param_idx, param_idx + 1
        ));
        args.push(term.clone());
        args.push(term.clone());
        param_idx += 2;
    }

    let where_clause = conditions.join(" AND ");

    let order_clause = if !search_terms.is_empty() && sort == "id_desc" {
        let first = search_terms[0].trim_matches('%');
        format!(
            "CASE \
               WHEN lower(name) LIKE '{}%' THEN 3 \
               WHEN lower(name) LIKE '%{}%' THEN 2 \
               ELSE 1 \
             END DESC, id DESC",
            first, first
        )
    } else {
        match sort.as_str() {
            "price_asc" => "price ASC".to_string(),
            "price_desc" => "price DESC".to_string(),
            "name_asc" => "name ASC".to_string(),
            "name_desc" => "name DESC".to_string(),
            _ => "id DESC".to_string(),
        }
    };

    let count_sql = format!("SELECT COUNT(*) FROM products WHERE {}", where_clause);
    let select_sql = format!(
        "SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, images, attributes, \
         featured, active, created_at, updated_at \
         FROM products WHERE {} ORDER BY {} LIMIT ${}::bigint OFFSET ${}::bigint",
        where_clause, order_clause, param_idx, param_idx + 1
    );

    let mut count_query = sqlx::query_scalar::<_, i64>(&count_sql);
    for a in &args {
        count_query = count_query.bind(a);
    }
    let total: i64 = count_query.fetch_one(&pool).await?;

    let offset = (page - 1) * per_page;
    let mut select_query = sqlx::query_as::<_, Product>(&select_sql);
    for a in &args {
        select_query = select_query.bind(a);
    }
    select_query = select_query.bind(per_page.to_string());
    select_query = select_query.bind(offset.to_string());

    let products = select_query.fetch_all(&pool).await?;
    let filtered: Vec<ProductResponse> = products.into_iter().map(ProductResponse::from_product).collect();

    let total_pages = (total as f64 / per_page as f64).ceil() as i64;

    Ok(Json(serde_json::json!({
        "products": filtered,
        "pagination": {
            "page": page,
            "per_page": per_page,
            "total": total,
            "total_pages": total_pages
        }
    })))
}

pub async fn get_product_by_slug(
    State(pool): State<PgPool>,
    Path(slug): Path<String>,
) -> Result<Json<ProductResponse>> {
    let product = sqlx::query_as::<_, Product>(
        "SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, \
         images, attributes, featured, active, created_at, updated_at \
         FROM products WHERE slug = $1 AND active = TRUE"
    )
    .bind(&slug)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Product '{}' not found", slug)))?;

    Ok(Json(ProductResponse::from_product(product)))
}

pub async fn get_featured_products(
    State(pool): State<PgPool>,
) -> Result<Json<Vec<ProductResponse>>> {
    let products = sqlx::query_as::<_, Product>(
        "SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, \
         images, attributes, featured, active, created_at, updated_at \
         FROM products WHERE featured = TRUE AND active = TRUE ORDER BY id DESC LIMIT 12"
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(products.into_iter().map(ProductResponse::from_product).collect()))
}

pub async fn admin_get_product(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
) -> Result<Json<ProductResponse>> {
    let product = sqlx::query_as::<_, Product>(
        "SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, \
         images, attributes, featured, active, created_at, updated_at \
         FROM products WHERE id = $1"
    )
    .bind(id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Product {} not found", id)))?;

    Ok(Json(ProductResponse::from_product(product)))
}

pub async fn admin_list_products(
    State(pool): State<PgPool>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>> {
    let page: i64 = params.get("page").and_then(|v| v.parse().ok()).unwrap_or(1);
    let per_page: i64 = params.get("per_page").and_then(|v| v.parse().ok()).unwrap_or(20);
    let search: Option<String> = params.get("q").or_else(|| params.get("search")).cloned();
    let offset = (page - 1) * per_page;

    let mut conditions: Vec<String> = vec![];
    let mut args: Vec<String> = vec![];
    let mut param_idx: i64 = 1;

    let search_terms: Vec<String> = search
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .map(|w| format!("%{}%", w.to_lowercase()))
        .collect();
    for term in &search_terms {
        conditions.push(format!(
            "(lower(p.name) LIKE ${} OR lower(p.description) LIKE ${})",
            param_idx, param_idx + 1
        ));
        args.push(term.clone());
        args.push(term.clone());
        param_idx += 2;
    }

    let where_clause = if conditions.is_empty() {
        "1=1".to_string()
    } else {
        conditions.join(" AND ")
    };

    let count_sql = format!("SELECT COUNT(*) FROM products p WHERE {}", where_clause);
    let mut count_query = sqlx::query_scalar::<_, i64>(&count_sql);
    for a in &args { count_query = count_query.bind(a); }
    let total: i64 = count_query.fetch_one(&pool).await?;

    let select_sql = format!(
        "SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, \
         images, attributes, featured, active, created_at, updated_at \
         FROM products p WHERE {} ORDER BY p.id DESC LIMIT ${}::bigint OFFSET ${}::bigint",
        where_clause, param_idx, param_idx + 1
    );
    let mut select_query = sqlx::query_as::<_, Product>(&select_sql);
    for a in &args { select_query = select_query.bind(a); }
    let products = select_query
        .bind(per_page.to_string())
        .bind(offset.to_string())
        .fetch_all(&pool)
        .await?;

    let categories: Vec<(i64, String)> = sqlx::query_as("SELECT id, name FROM categories")
        .fetch_all(&pool)
        .await?;
    let category_map: HashMap<i64, String> = categories.into_iter().collect();

    let total_pages = (total as f64 / per_page as f64).ceil() as i64;

    let products_json: Vec<serde_json::Value> = products.into_iter().map(|p| {
        let category_name = p.category_id.and_then(|id| category_map.get(&id)).cloned();
        let mut val = serde_json::to_value(ProductResponse::from_product(p)).unwrap();
        val["category_name"] = serde_json::json!(category_name);
        val
    }).collect();

    Ok(Json(serde_json::json!({
        "products": products_json,
        "pagination": {
            "page": page,
            "per_page": per_page,
            "total": total,
            "total_pages": total_pages
        }
    })))
}

pub async fn admin_create_product(
    State(pool): State<PgPool>,
    Json(req): Json<CreateProductRequest>,
) -> Result<Json<ProductResponse>> {
    let slug = req.slug.unwrap_or_else(|| to_slug(&req.name));
    let stock = req.stock_quantity.unwrap_or(0);
    let featured = req.featured.unwrap_or(false);
    let active = req.active.unwrap_or(true);
    let images_str = req.images
        .map(|v| v.to_string())
        .unwrap_or_else(|| "[]".to_string());
    let attributes_str = req.attributes
        .map(|v| v.to_string())
        .unwrap_or_else(|| "{}".to_string());

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO products (name, slug, description, price, compare_at_price, stock_quantity, \
         category_id, images, attributes, featured, active) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id"
    )
    .bind(&req.name)
    .bind(&slug)
    .bind(&req.description)
    .bind(req.price)
    .bind(req.compare_at_price)
    .bind(stock)
    .bind(req.category_id)
    .bind(&images_str)
    .bind(&attributes_str)
    .bind(featured)
    .bind(active)
    .fetch_one(&pool)
    .await?;

    let product = sqlx::query_as::<_, Product>(
        "SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, \
         images, attributes, featured, active, created_at, updated_at FROM products WHERE id = $1"
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(ProductResponse::from_product(product)))
}

pub async fn admin_update_product(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateProductRequest>,
) -> Result<Json<ProductResponse>> {
    let existing = sqlx::query_as::<_, Product>(
        "SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, \
         images, attributes, featured, active, created_at, updated_at FROM products WHERE id = $1"
    )
    .bind(id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Product {} not found", id)))?;

    let name = req.name.unwrap_or(existing.name);
    let slug = req.slug.unwrap_or(existing.slug);
    let description = req.description.or(existing.description);
    let price = req.price.unwrap_or(existing.price);
    let compare_at_price = req.compare_at_price.or(existing.compare_at_price);
    let stock_quantity = req.stock_quantity.unwrap_or(existing.stock_quantity);
    let category_id = req.category_id.or(existing.category_id);
    let images_str = req.images.map(|v| v.to_string()).unwrap_or(existing.images);
    let attributes_str = req.attributes.map(|v| v.to_string()).unwrap_or(existing.attributes);
    let featured = req.featured.unwrap_or(existing.featured);
    let active = req.active.unwrap_or(existing.active);

    sqlx::query(
        "UPDATE products SET name = $1, slug = $2, description = $3, price = $4, \
         compare_at_price = $5, stock_quantity = $6, category_id = $7, images = $8, \
         attributes = $9, featured = $10, active = $11, updated_at = NOW() WHERE id = $12"
    )
    .bind(&name)
    .bind(&slug)
    .bind(&description)
    .bind(price)
    .bind(compare_at_price)
    .bind(stock_quantity)
    .bind(category_id)
    .bind(&images_str)
    .bind(&attributes_str)
    .bind(featured)
    .bind(active)
    .bind(id)
    .execute(&pool)
    .await?;

    let product = sqlx::query_as::<_, Product>(
        "SELECT id, name, slug, description, price, compare_at_price, stock_quantity, category_id, \
         images, attributes, featured, active, created_at, updated_at FROM products WHERE id = $1"
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(ProductResponse::from_product(product)))
}

pub async fn admin_delete_product(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    let result = sqlx::query("DELETE FROM products WHERE id = $1")
        .bind(id)
        .execute(&pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Product {} not found", id)));
    }

    Ok(Json(serde_json::json!({ "message": "Product deleted" })))
}
