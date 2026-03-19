use axum::{extract::State, Json};
use serde::{Deserialize, Serialize};

use crate::errors::{AppError, Result};

#[derive(Clone)]
pub struct StripeConfig {
    pub secret_key: String,
}

#[derive(Debug, Deserialize)]
pub struct CreatePaymentIntentRequest {
    pub amount_cents: i64,
}

#[derive(Debug, Serialize)]
pub struct PaymentIntentResponse {
    pub client_secret: String,
}

pub async fn create_payment_intent(
    State(stripe_config): State<StripeConfig>,
    Json(req): Json<CreatePaymentIntentRequest>,
) -> Result<Json<PaymentIntentResponse>> {
    if req.amount_cents < 50 {
        return Err(AppError::BadRequest("Amount must be at least $0.50".to_string()));
    }

    let client = reqwest::Client::new();
    let params = [
        ("amount", req.amount_cents.to_string()),
        ("currency", "usd".to_string()),
        ("automatic_payment_methods[enabled]", "true".to_string()),
    ];

    let response = client
        .post("https://api.stripe.com/v1/payment_intents")
        .basic_auth(&stripe_config.secret_key, Some(""))
        .form(&params)
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Stripe request failed: {}", e)))?;

    let body: serde_json::Value = response
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Failed to parse Stripe response: {}", e)))?;

    if body["error"].is_object() {
        let message = body["error"]["message"]
            .as_str()
            .unwrap_or("Payment provider error")
            .to_string();
        return Err(AppError::BadRequest(message));
    }

    let client_secret = body["client_secret"]
        .as_str()
        .ok_or_else(|| AppError::Internal("Missing client_secret in Stripe response".to_string()))?
        .to_string();

    Ok(Json(PaymentIntentResponse { client_secret }))
}
