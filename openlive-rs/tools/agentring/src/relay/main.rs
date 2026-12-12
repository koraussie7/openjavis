use axum::{
    Extension, Json,
    http::{header, StatusCode},
    middleware,
    routing::{get, post},
    Router,
    extract::State,
};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use sqlx::SqlitePool;
use chrono::Utc;
use uuid::Uuid;
use serde::{Deserialize, Serialize};

/// Request/Response types for relay API

/// Pairing request
#[derive(serde::Deserialize)]
struct PairingRequest {
    device_id: String,
    public_key: String,
}

/// Pairing response
#[derive(serde::Serialize)]
struct PairingResponse {
    pairing_id: String,
    api_key: String,
}

/// Token request
#[derive(serde::Deserialize)]
struct TokenRequest {
    user_name: String,
}

/// Messages request
#[derive(serde::Deserialize)]
struct MessageRequest {
    content: String,
    recipient: String,
}

/// Messages response
struct MessageResponse {
    message_id: String,
    status: String,
}

#[tokio::main]
async fn main() {
    let pool = SqlitePool::connect("file:relay.db")
        .await
        .expect("Failed to connect to SQLite database");

    // Initialize database schema
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS pairings (
            id TEXT PRIMARY KEY,
            device_id TEXT NOT NULL,
            public_key TEXT NOT NULL,
            created_at TEXT NOT NULL
        )"
    )
    .execute(&pool)
    .await
    .expect("Failed to create pairings table");

    sqlx::query(
        "CREATE TABLE IF NOT EXISTS messages (
            id TEXT PRIMARY KEY,
            content TEXT NOT NULL,
            recipient TEXT NOT NULL,
            status TEXT DEFAULT 'pending',
            created_at TEXT NOT NULL
        )"
    )
    .execute(&pool)
    .await
    .expect("Failed to create messages table");

    let app = Router::new()
        .route("/api/health", get(health_check))
        .route("/api/pairing", post(pairing_create))
        .route("/api/call-state", get(call_state).post(call_state_update))
        .route("/api/push-notification", get(push_notification_status).post(push_notification_send))
        .route("/api/tokens", post(token_generate))
        .route("/api/messages", post(message_send));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

/// Health check endpoint
async fn health_check() -> String {
    "ok".to_string()
}

/// Pairing create endpoint
/// Current TS: POST /pairing { device_id, public_key }
/// Rust: Generate pairing ID, store in DB, return pairing info
async fn pairing_create(Extension(pool): Extension<SqlitePool>, Json(payload): Json<PairingRequest>) -> String {
    let pairing_id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO pairings (id, device_id, public_key, created_at) VALUES (?, ?, ?, ?)"
    )
    .bind(&pairing_id)
    .bind(&payload.device_id)
    .bind(&payload.public_key)
    .bind(&now)
    .execute(&pool)
    .await
    .expect("Failed to insert pairing");

    // Generate API key (simplified - in production use proper key generation)
    let api_key = format!("agentring_{}", &pairing_id[..8.min(pairing_id.len())]);

    let response = PairingResponse {
        pairing_id,
        api_key,
    };
    serde_json::to_string(&response).unwrap_or_default()
}

/// Call state endpoint
/// Current: GET /call/state - get call status
///        POST /call/state - update call status
async fn call_state() -> String {
    "call state info".to_string()
}

async fn call_state_update() -> String {
    "call state updated".to_string()
}

/// Push notification status
async fn push_notification_status() -> String {
    "push status".to_string()
}

/// Push notification send
async fn push_notification_send() -> String {
    "push sent".to_string()
}

/// Token generate (LiveKit token)
/// Current: Generate JWT with LiveKit capabilities
async fn token_generate(
    Extension(pool): Extension<SqlitePool>,
    Json(payload): Json<TokenRequest>,
) -> String {
    // In production, use livekit-rs or jsonwebtoken to generate LiveKit access token
    // For now, return a placeholder
    format!("livekit_token_for_{}", payload.user_name)
}

/// User model for JWT auth
#[derive(Debug, Serialize, Deserialize)]
struct User {
    user_id: String,
    username: String,
    role: String,
}

/// Message send
/// Current: POST /messages - route message to phone
async fn message_send(
    Extension(pool): Extension<SqlitePool>,
    Json(payload): Json<MessageRequest>,
) -> String {
    let message_id = Uuid::new_v4().to_string();
    let now = Utc::now().to_rfc3339();

    sqlx::query(
        "INSERT INTO messages (id, content, recipient, status, created_at) VALUES (?, ?, ?, 'pending', ?)"
    )
    .bind(&message_id)
    .bind(&payload.content)
    .bind(&payload.recipient)
    .bind(&now)
    .execute(&pool)
    .await
    .expect("Failed to insert message");

    serde_json::json!({"message_id": message_id, "status": "queued"}).to_string()
}