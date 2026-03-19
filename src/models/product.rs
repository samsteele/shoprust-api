use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub price: f64,
    pub compare_at_price: Option<f64>,
    pub stock_quantity: i64,
    pub category_id: Option<i64>,
    pub images: String,        // JSON stored as TEXT
    pub attributes: String,    // JSON stored as TEXT
    pub featured: bool,
    pub active: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ProductResponse {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub description: Option<String>,
    pub price: f64,
    pub compare_at_price: Option<f64>,
    pub stock_quantity: i64,
    pub category_id: Option<i64>,
    pub images: Value,
    pub attributes: Value,
    pub featured: bool,
    pub active: bool,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

impl ProductResponse {
    pub fn from_product(p: Product) -> Self {
        let images: Value = serde_json::from_str(&p.images).unwrap_or(Value::Array(vec![]));
        let attributes: Value = serde_json::from_str(&p.attributes).unwrap_or(Value::Object(serde_json::Map::new()));
        ProductResponse {
            id: p.id,
            name: p.name,
            slug: p.slug,
            description: p.description,
            price: p.price,
            compare_at_price: p.compare_at_price,
            stock_quantity: p.stock_quantity,
            category_id: p.category_id,
            images,
            attributes,
            featured: p.featured,
            active: p.active,
            created_at: p.created_at,
            updated_at: p.updated_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateProductRequest {
    pub name: String,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub price: f64,
    pub compare_at_price: Option<f64>,
    pub stock_quantity: Option<i64>,
    pub category_id: Option<i64>,
    pub images: Option<Value>,
    pub attributes: Option<Value>,
    pub featured: Option<bool>,
    pub active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProductRequest {
    pub name: Option<String>,
    pub slug: Option<String>,
    pub description: Option<String>,
    pub price: Option<f64>,
    pub compare_at_price: Option<f64>,
    pub stock_quantity: Option<i64>,
    pub category_id: Option<i64>,
    pub images: Option<Value>,
    pub attributes: Option<Value>,
    pub featured: Option<bool>,
    pub active: Option<bool>,
}
