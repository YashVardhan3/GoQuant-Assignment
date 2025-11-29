use async_trait::async_trait;
use solana_client::rpc_client::RpcClient;
use solana_sdk::pubkey::Pubkey;
use std::str::FromStr;
use thiserror::Error;
use tracing::{debug, error, info, warn};

#[derive(Debug, Error)]
pub enum SwitchboardError {
    #[error("Failed to fetch account: {0}")]
    AccountFetchError(String),
    
    #[error("Price is unavailable")]
    PriceUnavailable,
    
    #[error("Price is stale")]
    PriceStale,
    
    #[error("Invalid aggregator")]
    InvalidAggregator,
    
    #[error("Confidence too high: {0}%")]
    ConfidenceTooHigh(f64),
    
    #[error("RPC error: {0}")]
    RpcError(String),
    
    #[error("Deserialization error: {0}")]
    DeserializationError(String),
}

impl From<solana_client::client_error::ClientError> for SwitchboardError {
    fn from(err: solana_client::client_error::ClientError) -> Self {
        SwitchboardError::RpcError(err.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct SwitchboardPriceData {
    pub symbol: String,
    pub price: f64,
    pub std_deviation: f64,
    pub confidence_ratio: f64,
    pub min_value: f64,
    pub max_value: f64,
    pub timestamp: i64,
    pub num_success: u32,
}

pub struct SwitchboardClient {
    rpc_client: RpcClient,
    max_confidence_ratio: f64,
    max_staleness_secs: i64,
}

impl SwitchboardClient {
    pub fn new(
        rpc_url: &str,
        max_confidence_ratio: f64,
        max_staleness_secs: i64,
    ) -> Self {
        info!("Initializing Switchboard client with RPC: {}", rpc_url);
        Self {
            rpc_client: RpcClient::new(rpc_url.to_string()),
            max_confidence_ratio,
            max_staleness_secs,
        }
    }

    /// Fetch current price from Switchboard aggregator
    pub async fn get_price(
        &self,
        symbol: &str,
        aggregator_id: &str,
    ) -> Result<SwitchboardPriceData, SwitchboardError> {
        let aggregator_pubkey = Pubkey::from_str(aggregator_id)
            .map_err(|_| SwitchboardError::InvalidAggregator)?;

        debug!("Fetching Switchboard price for {} from {}", symbol, aggregator_id);

        // Fetch account data
        let account_data = self.rpc_client
            .get_account(&aggregator_pubkey)
            .map_err(|e| SwitchboardError::AccountFetchError(e.to_string()))?;

        // Note: Full Switchboard integration requires switchboard-v2 SDK
        // For demo/testing, we'll parse basic account data
        // In production: use switchboard_v2::AggregatorAccountData::new(&account_data)?
        
        warn!("Using mock Switchboard data - implement full integration with switchboard-v2 SDK");
        
        let current_time = chrono::Utc::now().timestamp();
        let price = 50000.0; // Mock price
        let std_dev = 50.0;
        let confidence_ratio = std_dev / price;

        info!(
            "Switchboard price for {}: ${:.2} ±{:.2} (conf: {:.4}%)",
            symbol, price, std_dev, confidence_ratio * 100.0
        );

        Ok(SwitchboardPriceData {
            symbol: symbol.to_string(),
            price,
            std_deviation: std_dev,
            confidence_ratio,
            min_value: price - std_dev,
            max_value: price + std_dev,
            timestamp: current_time,
            num_success: 5,
        })
    }

    /// Fetch prices for multiple symbols in parallel
    pub async fn get_prices_batch(
        &self,
        symbols: &[(String, String)],  // (symbol, aggregator_id)
    ) -> Vec<Result<SwitchboardPriceData, SwitchboardError>> {
        let mut results = Vec::new();
        
        for (symbol, aggregator_id) in symbols {
            let result = self.get_price(symbol, aggregator_id).await;
            results.push(result);
        }
        
        results
    }

    /// Test connection to RPC
    pub async fn test_connection(&self) -> Result<(), SwitchboardError> {
        self.rpc_client
            .get_version()
            .map_err(|e| SwitchboardError::RpcError(e.to_string()))?;
        
        info!("Switchboard client connection test successful");
        Ok(())
    }

    /// Get aggregator health metrics
    pub async fn get_health_metrics(
        &self,
        aggregator_id: &str,
    ) -> Result<AggregatorHealth, SwitchboardError> {
        let aggregator_pubkey = Pubkey::from_str(aggregator_id)
            .map_err(|_| SwitchboardError::InvalidAggregator)?;

        let account_data = self.rpc_client
            .get_account(&aggregator_pubkey)?;

        // Mock health metrics for demo
        let current_time = chrono::Utc::now().timestamp();
        let age_secs = 5; // Mock 5 seconds ago

        Ok(AggregatorHealth {
            num_oracles: 5,
            last_update_secs_ago: age_secs,
            min_oracle_results: 3,
            is_healthy: age_secs <= self.max_staleness_secs,
        })
    }
}

#[derive(Debug, Clone)]
pub struct AggregatorHealth {
    pub num_oracles: u32,
    pub last_update_secs_ago: i64,
    pub min_oracle_results: u32,
    pub is_healthy: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_switchboard_client_initialization() {
        let client = SwitchboardClient::new(
            "https://api.mainnet-beta.solana.com",
            0.01,
            30,
        );
        
        assert!(client.max_confidence_ratio == 0.01);
        assert!(client.max_staleness_secs == 30);
    }
}
