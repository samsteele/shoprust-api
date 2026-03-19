use axum::{
    extract::{Extension, Path, State},
    Json,
};
use sqlx::PgPool;

use crate::errors::{AppError, Result};
use crate::middleware::auth::{create_customer_token, AuthCustomer, JwtConfig};
use crate::models::customer::{
    Address, AuthResponse, CreateAddressRequest, Customer, CustomerPublic, LoginRequest,
    RegisterRequest, UpdateAddressRequest, UpdateCustomerRequest,
};
use crate::models::order::{CreateOrderRequest, Order, OrderResponse};

pub async fn register(
    State(pool): State<PgPool>,
    State(jwt_config): State<JwtConfig>,
    Json(req): Json<RegisterRequest>,
) -> Result<Json<AuthResponse>> {
    let existing: Option<(i64,)> = sqlx::query_as("SELECT id FROM customers WHERE email = $1")
        .bind(&req.email)
        .fetch_optional(&pool)
        .await?;

    if existing.is_some() {
        return Err(AppError::BadRequest("Email already registered".to_string()));
    }

    if req.password.len() < 6 {
        return Err(AppError::BadRequest("Password must be at least 6 characters".to_string()));
    }

    let password_hash = bcrypt::hash(&req.password, bcrypt::DEFAULT_COST)?;

    let customer = sqlx::query_as::<_, Customer>(
        "INSERT INTO customers (email, password_hash, first_name, last_name, phone) \
         VALUES ($1, $2, $3, $4, $5) \
         RETURNING id, email, password_hash, first_name, last_name, phone, created_at, updated_at"
    )
    .bind(&req.email)
    .bind(&password_hash)
    .bind(&req.first_name)
    .bind(&req.last_name)
    .bind(&req.phone)
    .fetch_one(&pool)
    .await?;

    let token = create_customer_token(&jwt_config, customer.id)?;

    Ok(Json(AuthResponse {
        token,
        customer: CustomerPublic::from_customer(customer),
    }))
}

pub async fn login(
    State(pool): State<PgPool>,
    State(jwt_config): State<JwtConfig>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<AuthResponse>> {
    let customer = sqlx::query_as::<_, Customer>(
        "SELECT id, email, password_hash, first_name, last_name, phone, created_at, updated_at \
         FROM customers WHERE email = $1"
    )
    .bind(&req.email)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::Unauthorized("Invalid email or password".to_string()))?;

    let valid = bcrypt::verify(&req.password, &customer.password_hash)?;
    if !valid {
        return Err(AppError::Unauthorized("Invalid email or password".to_string()));
    }

    let token = create_customer_token(&jwt_config, customer.id)?;

    Ok(Json(AuthResponse {
        token,
        customer: CustomerPublic::from_customer(customer),
    }))
}

pub async fn get_profile(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
) -> Result<Json<CustomerPublic>> {
    let customer = sqlx::query_as::<_, Customer>(
        "SELECT id, email, password_hash, first_name, last_name, phone, created_at, updated_at \
         FROM customers WHERE id = $1"
    )
    .bind(auth.id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Customer not found".to_string()))?;

    Ok(Json(CustomerPublic::from_customer(customer)))
}

pub async fn update_profile(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
    Json(req): Json<UpdateCustomerRequest>,
) -> Result<Json<CustomerPublic>> {
    let existing = sqlx::query_as::<_, Customer>(
        "SELECT id, email, password_hash, first_name, last_name, phone, created_at, updated_at \
         FROM customers WHERE id = $1"
    )
    .bind(auth.id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Customer not found".to_string()))?;

    let first_name = req.first_name.unwrap_or(existing.first_name);
    let last_name = req.last_name.unwrap_or(existing.last_name);
    let phone = req.phone.or(existing.phone);
    let email = req.email.unwrap_or(existing.email);

    sqlx::query(
        "UPDATE customers SET first_name = $1, last_name = $2, phone = $3, email = $4, updated_at = NOW() WHERE id = $5"
    )
    .bind(&first_name)
    .bind(&last_name)
    .bind(&phone)
    .bind(&email)
    .bind(auth.id)
    .execute(&pool)
    .await?;

    let customer = sqlx::query_as::<_, Customer>(
        "SELECT id, email, password_hash, first_name, last_name, phone, created_at, updated_at \
         FROM customers WHERE id = $1"
    )
    .bind(auth.id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(CustomerPublic::from_customer(customer)))
}

pub async fn list_addresses(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
) -> Result<Json<Vec<Address>>> {
    let addresses = sqlx::query_as::<_, Address>(
        "SELECT id, customer_id, address_type, first_name, last_name, address1, address2, \
         city, state, postal_code, country, is_default \
         FROM addresses WHERE customer_id = $1 ORDER BY is_default DESC, id ASC"
    )
    .bind(auth.id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(addresses))
}

pub async fn create_address(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
    Json(req): Json<CreateAddressRequest>,
) -> Result<Json<Address>> {
    let address_type = req.address_type.unwrap_or_else(|| "shipping".to_string());
    let is_default = req.is_default.unwrap_or(false);

    if is_default {
        sqlx::query("UPDATE addresses SET is_default = FALSE WHERE customer_id = $1")
            .bind(auth.id)
            .execute(&pool)
            .await?;
    }

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO addresses (customer_id, address_type, first_name, last_name, address1, address2, \
         city, state, postal_code, country, is_default) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) RETURNING id"
    )
    .bind(auth.id)
    .bind(&address_type)
    .bind(&req.first_name)
    .bind(&req.last_name)
    .bind(&req.address1)
    .bind(&req.address2)
    .bind(&req.city)
    .bind(&req.state)
    .bind(&req.postal_code)
    .bind(&req.country)
    .bind(is_default)
    .fetch_one(&pool)
    .await?;

    let addr = sqlx::query_as::<_, Address>(
        "SELECT id, customer_id, address_type, first_name, last_name, address1, address2, \
         city, state, postal_code, country, is_default FROM addresses WHERE id = $1"
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(addr))
}

pub async fn update_address(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateAddressRequest>,
) -> Result<Json<Address>> {
    let existing = sqlx::query_as::<_, Address>(
        "SELECT id, customer_id, address_type, first_name, last_name, address1, address2, \
         city, state, postal_code, country, is_default \
         FROM addresses WHERE id = $1 AND customer_id = $2"
    )
    .bind(id)
    .bind(auth.id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Address {} not found", id)))?;

    let address_type = req.address_type.unwrap_or(existing.address_type);
    let first_name = req.first_name.unwrap_or(existing.first_name);
    let last_name = req.last_name.unwrap_or(existing.last_name);
    let address1 = req.address1.unwrap_or(existing.address1);
    let address2 = req.address2.or(existing.address2);
    let city = req.city.unwrap_or(existing.city);
    let state = req.state.unwrap_or(existing.state);
    let postal_code = req.postal_code.unwrap_or(existing.postal_code);
    let country = req.country.unwrap_or(existing.country);
    let is_default = req.is_default.unwrap_or(existing.is_default);

    if is_default {
        sqlx::query("UPDATE addresses SET is_default = FALSE WHERE customer_id = $1")
            .bind(auth.id)
            .execute(&pool)
            .await?;
    }

    sqlx::query(
        "UPDATE addresses SET address_type = $1, first_name = $2, last_name = $3, \
         address1 = $4, address2 = $5, city = $6, state = $7, postal_code = $8, \
         country = $9, is_default = $10 WHERE id = $11"
    )
    .bind(&address_type)
    .bind(&first_name)
    .bind(&last_name)
    .bind(&address1)
    .bind(&address2)
    .bind(&city)
    .bind(&state)
    .bind(&postal_code)
    .bind(&country)
    .bind(is_default)
    .bind(id)
    .execute(&pool)
    .await?;

    let addr = sqlx::query_as::<_, Address>(
        "SELECT id, customer_id, address_type, first_name, last_name, address1, address2, \
         city, state, postal_code, country, is_default FROM addresses WHERE id = $1"
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(addr))
}

pub async fn delete_address(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>> {
    let result = sqlx::query("DELETE FROM addresses WHERE id = $1 AND customer_id = $2")
        .bind(id)
        .bind(auth.id)
        .execute(&pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Address {} not found", id)));
    }

    Ok(Json(serde_json::json!({ "message": "Address deleted" })))
}

pub async fn list_orders(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
) -> Result<Json<Vec<OrderResponse>>> {
    let orders = sqlx::query_as::<_, Order>(
        "SELECT id, customer_id, status, subtotal, shipping_cost, tax, total, \
         shipping_address, billing_address, shipping_method, payment_method, items, created_at, updated_at \
         FROM orders WHERE customer_id = $1 ORDER BY id DESC"
    )
    .bind(auth.id)
    .fetch_all(&pool)
    .await?;

    Ok(Json(orders.into_iter().map(OrderResponse::from_order).collect()))
}

pub async fn create_order(
    State(pool): State<PgPool>,
    Extension(auth): Extension<AuthCustomer>,
    Json(req): Json<CreateOrderRequest>,
) -> Result<Json<OrderResponse>> {
    if req.items.is_empty() {
        return Err(AppError::BadRequest("Order must contain at least one item".to_string()));
    }

    // Fetch product prices from DB (never trust frontend prices)
    let mut order_items: Vec<serde_json::Value> = Vec::new();
    let mut subtotal: f64 = 0.0;

    for item in &req.items {
        if item.quantity <= 0 {
            return Err(AppError::BadRequest(format!("Invalid quantity for product {}", item.product_id)));
        }

        let product: Option<(i64, String, String, f64)> = sqlx::query_as(
            "SELECT id, name, slug, price FROM products WHERE id = $1 AND active = TRUE"
        )
        .bind(item.product_id)
        .fetch_optional(&pool)
        .await?;

        let (prod_id, prod_name, prod_slug, prod_price) = product
            .ok_or_else(|| AppError::BadRequest(format!("Product {} not found or unavailable", item.product_id)))?;

        let line_total = prod_price * item.quantity as f64;
        subtotal += line_total;

        order_items.push(serde_json::json!({
            "product_id": prod_id,
            "name": prod_name,
            "slug": prod_slug,
            "price": prod_price,
            "quantity": item.quantity,
            "line_total": line_total,
        }));
    }

    // Validate shipping method against known options (never trust frontend price)
    let valid_shipping_methods = [
        ("standard",  5.99_f64),
        ("express",  12.99_f64),
        ("overnight", 24.99_f64),
    ];
    let method_id = req.shipping_method
        .get("id")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let shipping_cost = valid_shipping_methods.iter()
        .find(|(id, _)| *id == method_id)
        .map(|(_, price)| *price)
        .ok_or_else(|| AppError::BadRequest("Invalid shipping method".to_string()))?;

    let tax = (subtotal * 0.10 * 100.0).round() / 100.0;
    let total = ((subtotal + shipping_cost + tax) * 100.0).round() / 100.0;

    let items_json = serde_json::to_string(&order_items)
        .map_err(|_| AppError::Internal("Failed to serialize items".to_string()))?;
    let shipping_address_json = serde_json::to_string(&req.shipping_address)
        .map_err(|_| AppError::Internal("Failed to serialize shipping address".to_string()))?;
    let billing_address_json = serde_json::to_string(&req.billing_address)
        .map_err(|_| AppError::Internal("Failed to serialize billing address".to_string()))?;
    let shipping_method_json = serde_json::to_string(&req.shipping_method)
        .map_err(|_| AppError::Internal("Failed to serialize shipping method".to_string()))?;

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO orders (customer_id, status, subtotal, shipping_cost, tax, total, \
         shipping_address, billing_address, shipping_method, payment_method, items) \
         VALUES ($1, 'pending', $2, $3, $4, $5, $6, $7, $8, $9, $10) RETURNING id"
    )
    .bind(auth.id)
    .bind(subtotal)
    .bind(shipping_cost)
    .bind(tax)
    .bind(total)
    .bind(&shipping_address_json)
    .bind(&billing_address_json)
    .bind(&shipping_method_json)
    .bind(&req.payment_method)
    .bind(&items_json)
    .fetch_one(&pool)
    .await?;

    // Clear the customer's cart session if provided
    if let Some(session_id) = &req.session_id {
        sqlx::query("DELETE FROM cart_items WHERE session_id = $1")
            .bind(session_id)
            .execute(&pool)
            .await?;
    }

    let order = sqlx::query_as::<_, Order>(
        "SELECT id, customer_id, status, subtotal, shipping_cost, tax, total, \
         shipping_address, billing_address, shipping_method, payment_method, items, created_at, updated_at \
         FROM orders WHERE id = $1"
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(OrderResponse::from_order(order)))
}

pub async fn admin_list_customers(
    State(pool): State<PgPool>,
) -> Result<Json<Vec<CustomerPublic>>> {
    let customers = sqlx::query_as::<_, Customer>(
        "SELECT id, email, password_hash, first_name, last_name, phone, created_at, updated_at \
         FROM customers ORDER BY id DESC"
    )
    .fetch_all(&pool)
    .await?;

    Ok(Json(customers.into_iter().map(CustomerPublic::from_customer).collect()))
}

pub async fn admin_update_customer(
    State(pool): State<PgPool>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateCustomerRequest>,
) -> Result<Json<CustomerPublic>> {
    let existing = sqlx::query_as::<_, Customer>(
        "SELECT id, email, password_hash, first_name, last_name, phone, created_at, updated_at \
         FROM customers WHERE id = $1"
    )
    .bind(id)
    .fetch_optional(&pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Customer {} not found", id)))?;

    let first_name = req.first_name.unwrap_or(existing.first_name);
    let last_name = req.last_name.unwrap_or(existing.last_name);
    let phone = req.phone.or(existing.phone);
    let email = req.email.unwrap_or(existing.email);

    sqlx::query(
        "UPDATE customers SET first_name = $1, last_name = $2, phone = $3, email = $4, updated_at = NOW() WHERE id = $5"
    )
    .bind(&first_name)
    .bind(&last_name)
    .bind(&phone)
    .bind(&email)
    .bind(id)
    .execute(&pool)
    .await?;

    let customer = sqlx::query_as::<_, Customer>(
        "SELECT id, email, password_hash, first_name, last_name, phone, created_at, updated_at \
         FROM customers WHERE id = $1"
    )
    .bind(id)
    .fetch_one(&pool)
    .await?;

    Ok(Json(CustomerPublic::from_customer(customer)))
}
