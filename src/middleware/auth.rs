use axum::{
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use jsonwebtoken::{decode, DecodingKey, Validation, Algorithm};
use serde::{Deserialize, Serialize};

use crate::errors::AppError;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Claims {
    pub sub: String,       // user id as string
    pub role: String,      // "customer" or "admin"
    pub exp: usize,
    pub iat: usize,
}

#[derive(Clone)]
pub struct JwtConfig {
    pub secret: String,
}

impl JwtConfig {
    pub fn new(secret: String) -> Self {
        JwtConfig { secret }
    }

    pub fn encode(&self, claims: Claims) -> Result<String, jsonwebtoken::errors::Error> {
        use jsonwebtoken::{encode, EncodingKey, Header};
        encode(&Header::default(), &claims, &EncodingKey::from_secret(self.secret.as_bytes()))
    }

    pub fn decode(&self, token: &str) -> Result<Claims, jsonwebtoken::errors::Error> {
        let mut validation = Validation::new(Algorithm::HS256);
        validation.validate_exp = true;
        let data = decode::<Claims>(
            token,
            &DecodingKey::from_secret(self.secret.as_bytes()),
            &validation,
        )?;
        Ok(data.claims)
    }
}

pub fn create_customer_token(jwt_config: &JwtConfig, customer_id: i64) -> Result<String, AppError> {
    let now = chrono::Utc::now().timestamp() as usize;
    let claims = Claims {
        sub: customer_id.to_string(),
        role: "customer".to_string(),
        exp: now + 7 * 24 * 3600,  // 7 days
        iat: now,
    };
    jwt_config.encode(claims).map_err(AppError::Jwt)
}

pub fn create_admin_token(jwt_config: &JwtConfig, admin_id: i64) -> Result<String, AppError> {
    let now = chrono::Utc::now().timestamp() as usize;
    let claims = Claims {
        sub: admin_id.to_string(),
        role: "admin".to_string(),
        exp: now + 24 * 3600,  // 1 day
        iat: now,
    };
    jwt_config.encode(claims).map_err(AppError::Jwt)
}

fn extract_token(req: &Request) -> Option<String> {
    req.headers()
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string())
}

#[derive(Clone, Debug)]
pub struct AuthCustomer {
    pub id: i64,
}

#[derive(Clone, Debug)]
pub struct AuthAdmin {
    pub id: i64,
}

pub async fn require_customer_auth(
    State(jwt_config): State<JwtConfig>,
    mut req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let token = extract_token(&req)
        .ok_or_else(|| AppError::Unauthorized("Missing authorization token".to_string()))?;

    let claims = jwt_config
        .decode(&token)
        .map_err(|_| AppError::Unauthorized("Invalid or expired token".to_string()))?;

    if claims.role != "customer" {
        return Err(AppError::Unauthorized("Customer access required".to_string()));
    }

    let customer_id: i64 = claims
        .sub
        .parse()
        .map_err(|_| AppError::Unauthorized("Invalid token subject".to_string()))?;

    req.extensions_mut().insert(AuthCustomer { id: customer_id });
    Ok(next.run(req).await)
}

pub async fn require_admin_auth(
    State(jwt_config): State<JwtConfig>,
    mut req: Request,
    next: Next,
) -> Result<Response, AppError> {
    let token = extract_token(&req)
        .ok_or_else(|| AppError::Unauthorized("Missing authorization token".to_string()))?;

    let claims = jwt_config
        .decode(&token)
        .map_err(|_| AppError::Unauthorized("Invalid or expired token".to_string()))?;

    if claims.role != "admin" {
        return Err(AppError::Unauthorized("Admin access required".to_string()));
    }

    let admin_id: i64 = claims
        .sub
        .parse()
        .map_err(|_| AppError::Unauthorized("Invalid token subject".to_string()))?;

    req.extensions_mut().insert(AuthAdmin { id: admin_id });
    Ok(next.run(req).await)
}
