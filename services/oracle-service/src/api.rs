use crate::cache::{CacheError, CachedPrice, PriceCache, PriceUpdate};
use axum::{
    extract::{Path, Query, State, ws::{Message, WebSocket, WebSocketUpgrade}},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::broadcast;
use tower_http::cors::{Any, CorsLayer};
use tracing::{debug, error, info, warn};

pub struct AppState {
    pub price_cache: Arc<PriceCache>,
}

pub fn create_router(state: Arc<AppState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .route("/health", get(health_check))
        .route("/oracle/price/:symbol", get(get_price))
        .route("/oracle/prices", get(get_all_prices))
        .route("/oracle/history/:symbol", get(get_price_history))
        .route("/oracle/stats", get(get_stats))
        .route("/ws/prices", get(websocket_handler))
        .route("/ws/prices/:symbol", get(websocket_symbol_handler))
        .layer(cors)
        .with_state(state)
}

// ============================================================================
// REST API Endpoints
// ============================================================================

/// Health check endpoint
async fn health_check(State(state): State<Arc<AppState>>) -> Result<Json<HealthResponse>, ApiError> {
    state.price_cache.health_check().await?;
    
    Ok(Json(HealthResponse {
        status: "healthy".to_string(),
        timestamp: chrono::Utc::now().timestamp(),
    }))
}

/// Get current price for a symbol
async fn get_price(
    State(state): State<Arc<AppState>>,
    Path(symbol): Path<String>,
) -> Result<Json<CachedPrice>, ApiError> {
    debug!("GET /oracle/price/{}", symbol);
    
    let price = state.price_cache.get_price(&symbol).await?;
    Ok(Json(price))
}

/// Get all current prices
async fn get_all_prices(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<CachedPrice>>, ApiError> {
    debug!("GET /oracle/prices");
    
    let prices = state.price_cache.get_all_prices().await?;
    Ok(Json(prices))
}

/// Get price history for a symbol
async fn get_price_history(
    State(state): State<Arc<AppState>>,
    Path(symbol): Path<String>,
    Query(params): Query<HistoryParams>,
) -> Result<Json<PriceHistoryResponse>, ApiError> {
    debug!("GET /oracle/history/{} with limit {}", symbol, params.limit);
    
    let limit = params.limit.unwrap_or(100).min(1000);
    let history = state.price_cache.get_price_history(&symbol, limit).await?;
    
    Ok(Json(PriceHistoryResponse {
        symbol,
        history,
        count: history.len(),
    }))
}

/// Get cache statistics
async fn get_stats(
    State(state): State<Arc<AppState>>,
) -> Result<Json<StatsResponse>, ApiError> {
    debug!("GET /oracle/stats");
    
    let stats = state.price_cache.get_stats().await?;
    
    Ok(Json(StatsResponse {
        cached_symbols: stats.cached_symbols,
        total_historical_records: stats.total_historical_records,
        timestamp: chrono::Utc::now().timestamp(),
    }))
}

// ============================================================================
// WebSocket Handlers
// ============================================================================

/// WebSocket handler for all price updates
async fn websocket_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> Response {
    info!("WebSocket connection requested for all prices");
    ws.on_upgrade(|socket| handle_websocket(socket, state, None))
}

/// WebSocket handler for specific symbol price updates
async fn websocket_symbol_handler(
    ws: WebSocketUpgrade,
    Path(symbol): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Response {
    info!("WebSocket connection requested for symbol: {}", symbol);
    ws.on_upgrade(|socket| handle_websocket(socket, state, Some(symbol)))
}

async fn handle_websocket(
    mut socket: WebSocket,
    state: Arc<AppState>,
    filter_symbol: Option<String>,
) {
    let mut rx = state.price_cache.subscribe();

    // Send welcome message
    let welcome = WsMessage {
        msg_type: "connected".to_string(),
        data: serde_json::json!({
            "message": "Connected to oracle price feed",
            "filter": filter_symbol.as_ref().unwrap_or(&"all".to_string()),
        }),
    };
    
    if let Ok(json) = serde_json::to_string(&welcome) {
        let _ = socket.send(Message::Text(json)).await;
    }

    // Stream price updates
    loop {
        tokio::select! {
            Ok(price_update) = rx.recv() => {
                // Filter by symbol if requested
                if let Some(ref symbol) = filter_symbol {
                    if &price_update.symbol != symbol {
                        continue;
                    }
                }

                let message = WsMessage {
                    msg_type: "price_update".to_string(),
                    data: serde_json::to_value(&price_update).unwrap(),
                };

                if let Ok(json) = serde_json::to_string(&message) {
                    if socket.send(Message::Text(json)).await.is_err() {
                        info!("WebSocket connection closed");
                        break;
                    }
                }
            }
            
            Some(msg) = socket.recv() => {
                match msg {
                    Ok(Message::Close(_)) => {
                        info!("WebSocket client disconnected");
                        break;
                    }
                    Ok(Message::Ping(ping)) => {
                        let _ = socket.send(Message::Pong(ping)).await;
                    }
                    Err(e) => {
                        error!("WebSocket error: {}", e);
                        break;
                    }
                    _ => {}
                }
            }
        }
    }
}

// ============================================================================
// Request/Response Types
// ============================================================================

#[derive(Debug, Deserialize)]
pub struct HistoryParams {
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub timestamp: i64,
}

#[derive(Debug, Serialize)]
pub struct PriceHistoryResponse {
    pub symbol: String,
    pub history: Vec<crate::cache::HistoricalPrice>,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct StatsResponse {
    pub cached_symbols: usize,
    pub total_historical_records: usize,
    pub timestamp: i64,
}

#[derive(Debug, Serialize)]
pub struct WsMessage {
    #[serde(rename = "type")]
    pub msg_type: String,
    pub data: serde_json::Value,
}

// ============================================================================
// Error Handling
// ============================================================================

pub enum ApiError {
    CacheError(CacheError),
    NotFound(String),
    InternalError(String),
}

impl From<CacheError> for ApiError {
    fn from(err: CacheError) -> Self {
        match err {
            CacheError::PriceNotFound => ApiError::NotFound("Price not found".to_string()),
            _ => ApiError::CacheError(err),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            ApiError::CacheError(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
            ApiError::NotFound(msg) => (StatusCode::NOT_FOUND, msg),
            ApiError::InternalError(msg) => (StatusCode::INTERNAL_SERVER_ERROR, msg),
        };

        let body = Json(serde_json::json!({
            "error": message,
            "status": status.as_u16(),
        }));

        (status, body).into_response()
    }
}
