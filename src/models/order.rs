use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
pub struct Order {
    pub id: i64,
    pub customer_id: i64,
    pub status: String,
    pub subtotal: f64,
    pub shipping_cost: f64,
    pub tax: f64,
    pub total: f64,
    pub shipping_address: String,  // JSON as TEXT
    pub billing_address: String,   // JSON as TEXT
    pub shipping_method: String,   // JSON as TEXT
    pub payment_method: String,
    pub items: String,             // JSON as TEXT
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct OrderResponse {
    pub id: i64,
    pub customer_id: i64,
    pub status: String,
    pub subtotal: f64,
    pub shipping_cost: f64,
    pub tax: f64,
    pub total: f64,
    pub shipping_address: Value,
    pub billing_address: Value,
    pub shipping_method: Value,
    pub payment_method: String,
    pub items: Value,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

impl OrderResponse {
    pub fn from_order(o: Order) -> Self {
        let shipping_address: Value = serde_json::from_str(&o.shipping_address).unwrap_or(Value::Null);
        let billing_address: Value = serde_json::from_str(&o.billing_address).unwrap_or(Value::Null);
        let shipping_method: Value = serde_json::from_str(&o.shipping_method).unwrap_or(Value::Null);
        let items: Value = serde_json::from_str(&o.items).unwrap_or(Value::Array(vec![]));
        OrderResponse {
            id: o.id,
            customer_id: o.customer_id,
            status: o.status,
            subtotal: o.subtotal,
            shipping_cost: o.shipping_cost,
            tax: o.tax,
            total: o.total,
            shipping_address,
            billing_address,
            shipping_method,
            payment_method: o.payment_method,
            items,
            created_at: o.created_at,
            updated_at: o.updated_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CheckoutItemRequest {
    pub product_id: i64,
    pub quantity: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateOrderRequest {
    pub shipping_address: Value,
    pub billing_address: Value,
    pub shipping_method: Value,  // { id, name, description, price }
    pub payment_method: String,
    pub items: Vec<CheckoutItemRequest>,
    pub session_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, sqlx::FromRow)]
pub struct AdminOrderRow {
    pub id: i64,
    pub customer_id: i64,
    pub customer_email: String,
    pub customer_first_name: String,
    pub customer_last_name: String,
    pub status: String,
    pub subtotal: f64,
    pub shipping_cost: f64,
    pub tax: f64,
    pub total: f64,
    pub shipping_address: String,
    pub billing_address: String,
    pub shipping_method: String,
    pub payment_method: String,
    pub items: String,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AdminOrderResponse {
    pub id: i64,
    pub customer_id: i64,
    pub customer_email: String,
    pub customer_name: String,
    pub status: String,
    pub subtotal: f64,
    pub shipping_cost: f64,
    pub tax: f64,
    pub total: f64,
    pub shipping_address: Value,
    pub billing_address: Value,
    pub shipping_method: Value,
    pub payment_method: String,
    pub items: Value,
    pub created_at: NaiveDateTime,
    pub updated_at: NaiveDateTime,
}

impl AdminOrderResponse {
    pub fn from_row(r: AdminOrderRow) -> Self {
        AdminOrderResponse {
            id: r.id,
            customer_id: r.customer_id,
            customer_email: r.customer_email.clone(),
            customer_name: format!("{} {}", r.customer_first_name, r.customer_last_name),
            status: r.status,
            subtotal: r.subtotal,
            shipping_cost: r.shipping_cost,
            tax: r.tax,
            total: r.total,
            shipping_address: serde_json::from_str(&r.shipping_address).unwrap_or(Value::Null),
            billing_address: serde_json::from_str(&r.billing_address).unwrap_or(Value::Null),
            shipping_method: serde_json::from_str(&r.shipping_method).unwrap_or(Value::Null),
            payment_method: r.payment_method,
            items: serde_json::from_str(&r.items).unwrap_or(Value::Array(vec![])),
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateOrderStatusRequest {
    pub status: String,
}
