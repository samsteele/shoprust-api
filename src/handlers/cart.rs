use axum::{
    extract::{Path, State},
    Json,
};
use sqlx::PgPool;

use crate::errors::{AppError, Result};
use crate::models::cart::{AddToCartRequest, CartItemWithProduct, UpdateCartItemRequest};

pub async fn get_cart(
    State(pool): State<PgPool>,
    Path(session_id): Path<String>,
) -> Result<Json<serde_json::Value>> {
    let rows: Vec<(i64, String, i64, i64, chrono::NaiveDateTime, String, String, f64, String)> = sqlx::query_as(
        r#"
        SELECT
            ci.id,
            ci.session_id,
            ci.product_id,
            ci.quantity,
            ci.created_at,
            p.name,
            p.slug,
            p.price,
            p.images
        FROM cart_items ci
        JOIN products p ON p.id = ci.product_id
        WHERE ci.session_id = $1
        ORDER BY ci.id ASC
        "#,
    )
    .bind(&session_id)
    .fetch_all(&pool)
    .await?;

    let items: Vec<CartItemWithProduct> = rows
        .into_iter()
        .map(|(id, sess, product_id, quantity, created_at, product_name, product_slug, product_price, product_images_str)| {
            let product_images: serde_json::Value =
                serde_json::from_str(&product_images_str).unwrap_or(serde_json::Value::Array(vec![]));
            CartItemWithProduct {
                id,
                session_id: sess,
                product_id,
                quantity,
                created_at,
                product_name,
                product_slug,
                product_price,
                product_images,
            }
        })
        .collect();

    let total: f64 = items.iter().map(|i| i.product_price * i.quantity as f64).sum();
    let item_count = items.len();

    Ok(Json(serde_json::json!({
        "session_id": session_id,
        "items": items,
        "total": total,
        "item_count": item_count
    })))
}

pub async fn add_to_cart(
    State(pool): State<PgPool>,
    Path(session_id): Path<String>,
    Json(req): Json<AddToCartRequest>,
) -> Result<Json<serde_json::Value>> {
    if req.quantity < 1 {
        return Err(AppError::BadRequest("Quantity must be at least 1".to_string()));
    }

    let product_exists: Option<(i64,)> =
        sqlx::query_as("SELECT id FROM products WHERE id = $1 AND active = TRUE")
            .bind(req.product_id)
            .fetch_optional(&pool)
            .await?;

    if product_exists.is_none() {
        return Err(AppError::NotFound(format!("Product {} not found", req.product_id)));
    }

    sqlx::query(
        r#"INSERT INTO cart_items (session_id, product_id, quantity)
           VALUES ($1, $2, $3)
           ON CONFLICT(session_id, product_id)
           DO UPDATE SET quantity = cart_items.quantity + EXCLUDED.quantity"#,
    )
    .bind(&session_id)
    .bind(req.product_id)
    .bind(req.quantity)
    .execute(&pool)
    .await?;

    get_cart(State(pool), Path(session_id)).await
}

pub async fn update_cart_item(
    State(pool): State<PgPool>,
    Path((session_id, product_id)): Path<(String, i64)>,
    Json(req): Json<UpdateCartItemRequest>,
) -> Result<Json<serde_json::Value>> {
    if req.quantity < 1 {
        sqlx::query("DELETE FROM cart_items WHERE session_id = $1 AND product_id = $2")
            .bind(&session_id)
            .bind(product_id)
            .execute(&pool)
            .await?;
    } else {
        let result =
            sqlx::query("UPDATE cart_items SET quantity = $1 WHERE session_id = $2 AND product_id = $3")
                .bind(req.quantity)
                .bind(&session_id)
                .bind(product_id)
                .execute(&pool)
                .await?;

        if result.rows_affected() == 0 {
            return Err(AppError::NotFound("Cart item not found".to_string()));
        }
    }

    get_cart(State(pool), Path(session_id)).await
}

pub async fn remove_from_cart(
    State(pool): State<PgPool>,
    Path((session_id, product_id)): Path<(String, i64)>,
) -> Result<Json<serde_json::Value>> {
    let result = sqlx::query("DELETE FROM cart_items WHERE session_id = $1 AND product_id = $2")
        .bind(&session_id)
        .bind(product_id)
        .execute(&pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound("Cart item not found".to_string()));
    }

    get_cart(State(pool), Path(session_id)).await
}
