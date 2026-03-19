use axum::{
    extract::{Extension, Path, State},
    Json,
};
use serde::Deserialize;
use sqlx::PgPool;

use crate::errors::Result;
use crate::middleware::auth::AuthCustomer;
use crate::models::product::{Product, ProductResponse};

#[derive(Deserialize)]
pub struct AddWishlistRequest {
    pub product_id: i64,
}

pub async fn get_wishlist(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
) -> Result<Json<serde_json::Value>> {
    let products = sqlx::query_as::<_, Product>(
        "SELECT p.id, p.name, p.slug, p.description, p.price, p.compare_at_price, \
         p.stock_quantity, p.category_id, p.images, p.attributes, \
         p.featured, p.active, p.created_at, p.updated_at \
         FROM wishlist_items w \
         JOIN products p ON p.id = w.product_id \
         WHERE w.customer_id = $1 \
         ORDER BY w.id DESC",
    )
    .bind(auth.id)
    .fetch_all(&pool)
    .await?;

    let product_responses: Vec<ProductResponse> = products
        .into_iter()
        .map(ProductResponse::from_product)
        .collect();

    Ok(Json(serde_json::json!({ "products": product_responses })))
}

pub async fn add_to_wishlist(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
    Json(req): Json<AddWishlistRequest>,
) -> Result<Json<serde_json::Value>> {
    let product_exists: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM products WHERE id = $1 AND active = TRUE")
        .bind(req.product_id)
        .fetch_one(&pool)
        .await?;
    if product_exists.0 == 0 {
        return Err(crate::errors::AppError::NotFound("Product not found".to_string()));
    }

    let customer_exists: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM customers WHERE id = $1")
        .bind(auth.id)
        .fetch_one(&pool)
        .await?;
    if customer_exists.0 == 0 {
        return Err(crate::errors::AppError::Unauthorized("Customer account not found".to_string()));
    }

    sqlx::query(
        "INSERT INTO wishlist_items (customer_id, product_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
    )
    .bind(auth.id)
    .bind(req.product_id)
    .execute(&pool)
    .await?;

    Ok(Json(serde_json::json!({ "message": "Added to wishlist" })))
}

pub async fn remove_from_wishlist(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
    Path(product_id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    sqlx::query(
        "DELETE FROM wishlist_items WHERE customer_id = $1 AND product_id = $2",
    )
    .bind(auth.id)
    .bind(product_id)
    .execute(&pool)
    .await?;

    Ok(Json(serde_json::json!({ "message": "Removed from wishlist" })))
}
