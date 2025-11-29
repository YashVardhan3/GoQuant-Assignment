mod aggregator;
mod api;
mod cache;
mod clients;
mod config;
mod oracle_manager;

use crate::{
    api::{create_router, AppState},
    cache::PriceCache,
    config::Config,
    oracle_manager::OracleManager,
};
use std::sync::Arc;
use tokio::signal;
use tracing::{error, info};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "oracle_service=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    info!("Starting Oracle Service...");

    // Load configuration
    let config = Config::from_env().map_err(|e| {
        error!("Failed to load configuration: {}", e);
        e
    })?;

    info!("Configuration loaded successfully");

    // Initialize price cache
    let price_cache = Arc::new(
        PriceCache::new(
            &config.redis.url,
            &config.database.url,
            config.redis.cache_ttl_secs,
        )
        .await?,
    );

    info!("Price cache initialized");

    // Initialize oracle manager
    let oracle_manager = Arc::new(
        OracleManager::new(
            config.clone(),
            price_cache.clone(),
        )
        .await?,
    );

    info!("Oracle manager initialized");

    // Start price update loop
    let oracle_manager_clone = oracle_manager.clone();
    tokio::spawn(async move {
        if let Err(e) = oracle_manager_clone.run().await {
            error!("Oracle manager error: {}", e);
        }
    });

    // Create API router
    let app_state = Arc::new(AppState {
        price_cache: price_cache.clone(),
    });

    let app = create_router(app_state);

    // Start HTTP server
    let addr = format!("{}:{}", config.service.host, config.service.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    
    info!("Oracle Service listening on {}", addr);
    info!("WebSocket endpoint: ws://{}/ws/prices", addr);
    info!("REST API: http://{}/oracle/prices", addr);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    info!("Oracle Service stopped");

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    info!("Shutdown signal received");
}
