use async_trait::async_trait;
use solana_client::rpc_client::RpcClient;
use solana_sdk::pubkey::Pubkey;
use std::str::FromStr;
use thiserror::Error;
use tracing::{debug, error, info, warn};

#[derive(Debug, Error)]
pub enum PythError {
    #[error("Failed to fetch account: {0}")]
    AccountFetchError(String),
    
    #[error("Price is unavailable")]
    PriceUnavailable,
    
    #[error("Price is stale")]
    PriceStale,
    
    #[error("Invalid price feed")]
    InvalidPriceFeed,
    
    #[error("Confidence too high: {0}%")]
    ConfidenceTooHigh(f64),
    
    #[error("RPC error: {0}")]
    RpcError(String),
}

impl From<solana_client::client_error::ClientError> for PythError {
    fn from(err: solana_client::client_error::ClientError) -> Self {
        PythError::RpcError(err.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct PythPriceData {
    pub symbol: String,
    pub price: f64,
    pub confidence: f64,
    pub confidence_ratio: f64,  // confidence / price
    pub expo: i32,
    pub timestamp: i64,
}

pub struct PythClient {
    rpc_client: RpcClient,
    max_confidence_ratio: f64,  // e.g., 0.01 for 1%
    max_staleness_secs: i64,
}

impl PythClient {
    pub fn new(
        rpc_url: &str,
        max_confidence_ratio: f64,
        max_staleness_secs: i64,
    ) -> Self {
        info!("Initializing Pyth client with RPC: {}", rpc_url);
        Self {
            rpc_client: RpcClient::new(rpc_url.to_string()),
            max_confidence_ratio,
            max_staleness_secs,
        }
    }

    /// Fetch current price from Pyth price feed
    pub async fn get_price(
        &self,
        symbol: &str,
        price_feed_id: &str,
    ) -> Result<PythPriceData, PythError> {
        let price_feed_pubkey = Pubkey::from_str(price_feed_id)
            .map_err(|e| PythError::InvalidPriceFeed)?;

        debug!("Fetching Pyth price for {} from {}", symbol, price_feed_id);

        // Fetch account data
        let account_data = self.rpc_client
            .get_account(&price_feed_pubkey)
            .map_err(|e| PythError::AccountFetchError(e.to_string()))?;

        // Parse Pyth price feed
        let price_feed = pyth_sdk_solana::load_price_feed_from_account_info(
            &price_feed_pubkey,
            &account_data,
        )
        .map_err(|e| PythError::InvalidPriceFeed)?;

        // Get current price
        let price_data = price_feed
            .get_current_price()
            .ok_or(PythError::PriceUnavailable)?;

        // Check staleness
        let current_time = chrono::Utc::now().timestamp();
        let age_secs = current_time - price_data.publish_time;
        
        if age_secs > self.max_staleness_secs {
            warn!(
                "Pyth price for {} is stale: {} seconds old",
                symbol, age_secs
            );
            return Err(PythError::PriceStale);
        }

        // Convert to decimal price
        let price = price_data.price as f64 / 10_f64.powi(-price_data.expo);
        let confidence = price_data.conf as f64 / 10_f64.powi(-price_data.expo);
        let confidence_ratio = if price != 0.0 {
            confidence / price.abs()
        } else {
            return Err(PythError::PriceUnavailable);
        };

        // Validate confidence
        if confidence_ratio > self.max_confidence_ratio {
            warn!(
                "Pyth confidence too high for {}: {:.4}%",
                symbol,
                confidence_ratio * 100.0
            );
            return Err(PythError::ConfidenceTooHigh(confidence_ratio * 100.0));
        }

        info!(
            "Pyth price for {}: ${:.2} ±{:.2} (conf: {:.4}%)",
            symbol, price, confidence, confidence_ratio * 100.0
        );

        Ok(PythPriceData {
            symbol: symbol.to_string(),
            price,
            confidence,
            confidence_ratio,
            expo: price_data.expo,
            timestamp: price_data.publish_time,
        })
    }

    /// Fetch prices for multiple symbols in parallel
    pub async fn get_prices_batch(
        &self,
        symbols: &[(String, String)],  // (symbol, price_feed_id)
    ) -> Vec<Result<PythPriceData, PythError>> {
        let mut results = Vec::new();
        
        for (symbol, feed_id) in symbols {
            let result = self.get_price(symbol, feed_id).await;
            results.push(result);
        }
        
        results
    }

    /// Test connection to RPC
    pub async fn test_connection(&self) -> Result<(), PythError> {
        self.rpc_client
            .get_version()
            .map_err(|e| PythError::RpcError(e.to_string()))?;
        
        info!("Pyth client connection test successful");
        Ok(())
    }
}

#[async_trait]
pub trait PriceOracle: Send + Sync {
    async fn get_price(&self, symbol: &str) -> Result<f64, Box<dyn std::error::Error>>;
    async fn get_price_with_metadata(&self, symbol: &str) -> Result<PythPriceData, Box<dyn std::error::Error>>;
    fn source_name(&self) -> &str;
}

#[async_trait]
impl PriceOracle for PythClient {
    async fn get_price(&self, symbol: &str) -> Result<f64, Box<dyn std::error::Error>> {
        // Note: In production, you'd need to maintain a mapping of symbol -> feed_id
        Err("Direct price fetch requires feed_id".into())
    }

    async fn get_price_with_metadata(&self, symbol: &str) -> Result<PythPriceData, Box<dyn std::error::Error>> {
        // Note: In production, you'd need to maintain a mapping of symbol -> feed_id
        Err("Direct price fetch requires feed_id".into())
    }

    fn source_name(&self) -> &str {
        "Pyth"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_pyth_client_initialization() {
        let client = PythClient::new(
            "https://api.mainnet-beta.solana.com",
            0.01,
            30,
        );
        
        // Basic initialization test
        assert!(client.max_confidence_ratio == 0.01);
        assert!(client.max_staleness_secs == 30);
    }
}
