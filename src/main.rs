mod db;
mod errors;
mod handlers;
mod middleware;
mod models;
mod utils;

use axum::{
    extract::FromRef,
    middleware as axum_middleware,
    routing::{delete, get, post, put},
    Router,
};
use sqlx::PgPool;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;

use handlers::payments::StripeConfig;
use middleware::auth::JwtConfig;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub jwt_config: JwtConfig,
    pub stripe_config: StripeConfig,
}

impl FromRef<AppState> for PgPool {
    fn from_ref(state: &AppState) -> Self {
        state.pool.clone()
    }
}

impl FromRef<AppState> for JwtConfig {
    fn from_ref(state: &AppState) -> Self {
        state.jwt_config.clone()
    }
}

impl FromRef<AppState> for StripeConfig {
    fn from_ref(state: &AppState) -> Self {
        state.stripe_config.clone()
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ecommerce_backend=debug,tower_http=debug".into()),
        )
        .init();

    let _ = dotenvy::dotenv();

    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://shoprust:shoprust_dev@localhost:5432/ecommerce".to_string());

    let jwt_secret = std::env::var("JWT_SECRET")
        .unwrap_or_else(|_| "super_secret_jwt_key_change_in_production_please".to_string());

    tracing::info!("Connecting to database: {}", database_url);
    let pool = db::create_pool(&database_url).await?;

    tracing::info!("Running migrations...");
    db::run_migrations(&pool).await?;

    tracing::info!("Seeding database...");
    db::seed_data(&pool).await?;

    let stripe_secret = std::env::var("STRIPE_SECRET_KEY")
        .expect("STRIPE_SECRET_KEY must be set in environment or .env file");

    let jwt_config = JwtConfig::new(jwt_secret);
    let stripe_config = StripeConfig { secret_key: stripe_secret };
    let state = AppState { pool, jwt_config, stripe_config };

    let cors = CorsLayer::new()
        .allow_origin("http://localhost:3000".parse::<axum::http::HeaderValue>()?)
        .allow_methods([
            axum::http::Method::GET,
            axum::http::Method::POST,
            axum::http::Method::PUT,
            axum::http::Method::DELETE,
            axum::http::Method::OPTIONS,
        ])
        .allow_headers(Any);

    let app = build_router(state, cors);

    let addr = "0.0.0.0:8000";
    tracing::info!("Server listening on {}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}

fn build_router(state: AppState, cors: CorsLayer) -> Router {
    let public_routes = Router::new()
        .route("/api/categories", get(handlers::categories::list_categories))
        .route("/api/categories/:slug", get(handlers::categories::get_category_by_slug))
        .route("/api/categories/:slug/products", get(handlers::categories::get_category_products))
        .route("/api/products", get(handlers::products::list_products))
        .route("/api/products/featured", get(handlers::products::get_featured_products))
        .route("/api/products/:slug", get(handlers::products::get_product_by_slug))
        .route("/api/auth/register", post(handlers::customers::register))
        .route("/api/auth/login", post(handlers::customers::login))
        .route("/api/cart/:session_id", get(handlers::cart::get_cart))
        .route("/api/cart/:session_id/items", post(handlers::cart::add_to_cart))
        .route("/api/cart/:session_id/items/:product_id", put(handlers::cart::update_cart_item))
        .route("/api/cart/:session_id/items/:product_id", delete(handlers::cart::remove_from_cart))
        .route("/api/payments/create-intent", post(handlers::payments::create_payment_intent));

    let jwt_config_for_customer = state.jwt_config.clone();
    let customer_routes = Router::new()
        .route("/api/customer/profile", get(handlers::customers::get_profile))
        .route("/api/customer/profile", put(handlers::customers::update_profile))
        .route("/api/customer/addresses", get(handlers::customers::list_addresses))
        .route("/api/customer/addresses", post(handlers::customers::create_address))
        .route("/api/customer/addresses/:id", put(handlers::customers::update_address))
        .route("/api/customer/addresses/:id", delete(handlers::customers::delete_address))
        .route("/api/customer/orders", get(handlers::customers::list_orders))
        .route("/api/customer/orders", post(handlers::customers::create_order))
        .route("/api/customer/wishlist", get(handlers::wishlist::get_wishlist))
        .route("/api/customer/wishlist", post(handlers::wishlist::add_to_wishlist))
        .route("/api/customer/wishlist/:product_id", delete(handlers::wishlist::remove_from_wishlist))
        .layer(axum_middleware::from_fn_with_state(
            jwt_config_for_customer,
            middleware::auth::require_customer_auth,
        ));

    let jwt_config_for_admin = state.jwt_config.clone();
    let admin_routes = Router::new()
        .route("/api/admin/categories", get(handlers::categories::admin_list_categories))
        .route("/api/admin/categories", post(handlers::categories::admin_create_category))
        .route("/api/admin/categories/:id", put(handlers::categories::admin_update_category))
        .route("/api/admin/categories/:id", delete(handlers::categories::admin_delete_category))
        .route("/api/admin/products", get(handlers::products::admin_list_products))
        .route("/api/admin/products", post(handlers::products::admin_create_product))
        .route("/api/admin/products/:id", get(handlers::products::admin_get_product))
        .route("/api/admin/products/:id", put(handlers::products::admin_update_product))
        .route("/api/admin/products/:id", delete(handlers::products::admin_delete_product))
        .route("/api/admin/customers", get(handlers::customers::admin_list_customers))
        .route("/api/admin/customers/:id", put(handlers::customers::admin_update_customer))
        .route("/api/admin/stats", get(handlers::admin::admin_get_stats))
        .route("/api/admin/orders", get(handlers::admin::admin_list_orders))
        .route("/api/admin/orders/:id", get(handlers::admin::admin_get_order))
        .route("/api/admin/orders/:id", put(handlers::admin::admin_update_order))
        .layer(axum_middleware::from_fn_with_state(
            jwt_config_for_admin,
            middleware::auth::require_admin_auth,
        ));

    let admin_auth_routes = Router::new()
        .route("/api/admin/auth/login", post(handlers::admin::admin_login));

    Router::new()
        .merge(public_routes)
        .merge(customer_routes)
        .merge(admin_routes)
        .merge(admin_auth_routes)
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
