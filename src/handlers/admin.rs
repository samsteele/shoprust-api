use axum::{
    extract::{Path, State},
    Json,
};
use serde::Serialize;
use sqlx::PgPool;

use crate::errors::{AppError, Result};
use crate::middleware::auth::{create_admin_token, JwtConfig};
use crate::models::admin::{Admin, AdminAuthResponse, AdminLoginRequest, AdminPublic};
use crate::models::order::{AdminOrderResponse, AdminOrderRow, UpdateOrderStatusRequest};

#[derive(Debug, Serialize)]
pub struct AdminStats {
    pub total_revenue: f64,
    pub total_orders: i64,
    pub total_products: i64,
    pub total_customers: i64,
}

pub async fn admin_get_stats(
    State(pool): State<PgPool>,
) -> Result<Json<AdminStats>> {
    let (total_revenue, total_orders): (Option<f64>, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(total), 0)::float8, COUNT(*)::bigint FROM orders"
    )
    .fetch_one(&pool)
    .await?;

    let (total_products,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*)::bigint FROM products WHERE active = true"
    )
    .fetch_one(&pool)
    .await?;

    let (total_customers,): (i64,) = sqlx::query_as(
        "SELECT COUNT(*)::bigint FROM customers"
    )
    .fetch_one(&pool)
    .await?;

    Ok(Json(AdminStats {
        total_revenue: total_revenue.unwrap_or(0.0),
        total_orders,
        total_products,
        total_customers,
    }))
}

pub async fn admin_login(
    State(pool): State<PgPool>,
    State(jwt_config): State<JwtConfig>,
    Json(req): Json<AdminLoginRequest>,
) -> Result<Json<AdminAuthResponse>> {
    let admin = sqlx::query_as::<_, Admin>(
        "SELECT id, email, password_hash, name, created_at FROM admins WHERE email = $1"
    )
    .bind(&req.email)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::Unauthorized("Invalid email or password".to_string()))?;

    let valid = bcrypt::verify(&req.password, &admin.password_hash)?;
    if !valid {
        return Err(AppError::Unauthorized("Invalid email or password".to_string()));
    }

    let token = create_admin_token(&jwt_config, admin.id)?;

    Ok(Json(AdminAuthResponse {
        token,
        admin: AdminPublic::from_admin(admin),
    }))
}

const ORDER_JOIN_SELECT: &str =
    "SELECT o.id, o.customer_id, c.email as customer_email, \
     c.first_name as customer_first_name, c.last_name as customer_last_name, \
     o.status, o.subtotal, o.shipping_cost, o.tax, o.total, \
     o.shipping_address, o.billing_address, o.shipping_method, o.payment_method, \
     o.items, o.created_at, o.updated_at \
     FROM orders o JOIN customers c ON c.id = o.customer_id";

pub async fn admin_list_orders(
    State(pool): State<PgPool>,
) -> Result<Json<Vec<AdminOrderResponse>>> {
    let rows = sqlx::query_as::<_, AdminOrderRow>(
        &format!("{} ORDER BY o.id DESC", ORDER_JOIN_SELECT)
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(rows.into_iter().map(AdminOrderResponse::from_row).collect()))
}

pub async fn admin_get_order(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
) -> Result<Json<AdminOrderResponse>> {
    let row = sqlx::query_as::<_, AdminOrderRow>(
        &format!("{} WHERE o.id = $1", ORDER_JOIN_SELECT)
    )
    .bind(id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Order {} not found", id)))?;

    Ok(Json(AdminOrderResponse::from_row(row)))
}

pub async fn admin_update_order(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateOrderStatusRequest>,
) -> Result<Json<AdminOrderResponse>> {
    let valid_statuses = ["pending", "processing", "shipped", "delivered", "cancelled", "refunded"];
    if !valid_statuses.contains(&req.status.as_str()) {
        return Err(AppError::BadRequest(format!(
            "Invalid status. Must be one of: {}",
            valid_statuses.join(", ")
        )));
    }

    let result = sqlx::query("UPDATE orders SET status = $1, updated_at = NOW() WHERE id = $2")
        .bind(&req.status)
        .bind(id)
        .execute(&pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Order {} not found", id)));
    }

    let row = sqlx::query_as::<_, AdminOrderRow>(
        &format!("{} WHERE o.id = $1", ORDER_JOIN_SELECT)
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(AdminOrderResponse::from_row(row)))
}
