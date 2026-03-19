use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
pub struct CartItem {
    pub id: i64,
    pub session_id: String,
    pub product_id: i64,
    pub quantity: i64,
    pub created_at: NaiveDateTime,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct CartItemWithProduct {
    pub id: i64,
    pub session_id: String,
    pub product_id: i64,
    pub quantity: i64,
    pub created_at: NaiveDateTime,
    pub product_name: String,
    pub product_slug: String,
    pub product_price: f64,
    pub product_images: serde_json::Value,
}

#[derive(Debug, Deserialize)]
pub struct AddToCartRequest {
    pub product_id: i64,
    pub quantity: i64,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCartItemRequest {
    pub quantity: i64,
}
