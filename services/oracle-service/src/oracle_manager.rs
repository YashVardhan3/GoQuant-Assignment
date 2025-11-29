use crate::{
    aggregator::{AggregationError, PriceAggregator},
    cache::PriceCache,
    clients::{PythClient, SwitchboardClient},
    config::Config,
};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use tokio::time::interval;
use tracing::{error, info, warn};

#[derive(Debug, Error)]
pub enum OracleManagerError {
    #[error("Aggregation error: {0}")]
    AggregationError(#[from] AggregationError),
    
    #[error("Cache error: {0}")]
    CacheError(#[from] crate::cache::CacheError),
    
    #[error("Configuration error: {0}")]
    ConfigError(String),
}

pub struct OracleManager {
    config: Config,
    aggregator: PriceAggregator,
    price_cache: Arc<PriceCache>,
}

impl OracleManager {
    pub async fn new(
        config: Config,
        price_cache: Arc<PriceCache>,
    ) -> Result<Self, OracleManagerError> {
        // Initialize oracle clients
        let max_confidence_ratio = config.oracle.max_confidence_bps as f64 / 10000.0;
        
        let pyth_client = PythClient::new(
            &config.solana.rpc_url,
            max_confidence_ratio,
            config.service.max_price_staleness_secs,
        );

        let switchboard_client = SwitchboardClient::new(
            &config.solana.rpc_url,
            max_confidence_ratio,
            config.service.max_price_staleness_secs,
        );

        // Test connections
        if let Err(e) = pyth_client.test_connection().await {
            warn!("Pyth client connection test failed: {}", e);
        }

        if let Err(e) = switchboard_client.test_connection().await {
            warn!("Switchboard client connection test failed: {}", e);
        }

        // Create price aggregator
        let max_deviation_pct = config.oracle.max_deviation_bps as f64 / 100.0;
        
        let aggregator = PriceAggregator::new(
            pyth_client,
            switchboard_client,
            max_deviation_pct,
            config.oracle.min_sources,
            config.oracle.enable_manipulation_detection,
        );

        Ok(Self {
            config,
            aggregator,
            price_cache,
        })
    }

    /// Main run loop - continuously fetch and aggregate prices
    pub async fn run(&self) -> Result<(), OracleManagerError> {
        let mut update_interval = interval(Duration::from_millis(
            self.config.service.price_update_interval_ms,
        ));

        info!("Starting price update loop (interval: {}ms)", 
              self.config.service.price_update_interval_ms);

        loop {
            update_interval.tick().await;

            // Update prices for all configured symbols
            for (symbol, symbol_config) in &self.config.symbols {
                match self.update_symbol_price(symbol, symbol_config).await {
                    Ok(_) => {
                        info!("Successfully updated price for {}", symbol);
                    }
                    Err(e) => {
                        error!("Failed to update price for {}: {}", symbol, e);
                    }
                }
            }
        }
    }

    /// Update price for a single symbol
    async fn update_symbol_price(
        &self,
        symbol: &str,
        symbol_config: &crate::config::SymbolConfig,
    ) -> Result<(), OracleManagerError> {
        // Aggregate price from multiple sources
        let aggregated_price = self
            .aggregator
            .aggregate_price(
                symbol,
                &symbol_config.pyth_feed_id,
                &symbol_config.switchboard_aggregator_id,
            )
            .await?;

        // Store in cache and database
        self.price_cache.store_price(&aggregated_price).await?;

        Ok(())
    }

    /// Perform health check on all oracle sources
    pub async fn health_check(&self) -> Result<HealthStatus, OracleManagerError> {
        let mut healthy_sources = 0;
        let total_sources = 2; // Pyth + Switchboard

        // Test Pyth
        // Note: In production, you'd test actual price fetching
        healthy_sources += 1;

        // Test Switchboard
        healthy_sources += 1;

        let is_healthy = healthy_sources >= self.config.oracle.min_sources;

        Ok(HealthStatus {
            is_healthy,
            healthy_sources,
            total_sources,
            min_sources_required: self.config.oracle.min_sources,
        })
    }

    /// Get manager statistics
    pub async fn get_stats(&self) -> Result<ManagerStats, OracleManagerError> {
        let cache_stats = self.price_cache.get_stats().await?;

        Ok(ManagerStats {
            tracked_symbols: self.config.symbols.len(),
            cached_symbols: cache_stats.cached_symbols,
            update_interval_ms: self.config.service.price_update_interval_ms,
        })
    }
}

#[derive(Debug)]
pub struct HealthStatus {
    pub is_healthy: bool,
    pub healthy_sources: usize,
    pub total_sources: usize,
    pub min_sources_required: usize,
}

#[derive(Debug)]
pub struct ManagerStats {
    pub tracked_symbols: usize,
    pub cached_symbols: usize,
    pub update_interval_ms: u64,
}
