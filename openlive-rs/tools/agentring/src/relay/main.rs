use axum::{
    routing::{get, post},
    Router,
};
use sqlx::SqlitePool;

#[tokio::main]
async fn main() {
    let pool = sqlx::SqlitePool::connect_lazy("file:relay.db");

    let app = Router::new()
        .route("/api/health", get(health_check))
        .route("/api/pairing", post(pairing_create))
        .route("/api/call-state", get(call_state).post(call_state_update))
        .route("/api/push-notification", get(push_notification_status).post(push_notification_send))
        .route("/api/tokens", get(token_status).post(token_refresh))
        .route("/api/messages", get(message_list).post(message_send));

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn health_check() -> String {
    "ok".to_string()
}

async fn pairing_create() -> String {
    "pairing created".to_string()
}

async fn call_state() -> String {
    "call state".to_string()
}

async fn call_state_update() -> String {
    "call state updated".to_string()
}

async fn push_notification_status() -> String {
    "push notification status".to_string()
}

async fn push_notification_send() -> String {
    "push notification sent".to_string()
}

async fn token_status() -> String {
    "token status".to_string()
}

async fn token_refresh() -> String {
    "token refreshed".to_string()
}

async fn message_list() -> String {
    "message list".to_string()
}

async fn message_send() -> String {
    "message sent".to_string()
}