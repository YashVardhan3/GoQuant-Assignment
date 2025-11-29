use crate::clients::{PythClient, PythPriceData, SwitchboardClient, SwitchboardPriceData};
use std::collections::HashMap;
use thiserror::Error;
use tracing::{debug, error, info, warn};

#[derive(Debug, Error)]
pub enum AggregationError {
    #[error("No valid prices available")]
    NoPricesAvailable,
    
    #[error("Insufficient price sources: got {0}, need {1}")]
    InsufficientSources(usize, usize),
    
    #[error("Price deviation too high: {0}%")]
    DeviationTooHigh(f64),
    
    #[error("Manipulation detected: {0}")]
    ManipulationDetected(String),
    
    #[error("Price calculation error: {0}")]
    CalculationError(String),
}

#[derive(Debug, Clone)]
pub struct AggregatedPrice {
    pub symbol: String,
    pub median_price: f64,
    pub mean_price: f64,
    pub min_price: f64,
    pub max_price: f64,
    pub num_sources: usize,
    pub source_prices: Vec<SourcePrice>,
    pub confidence_score: f64,  // 0.0 to 1.0
    pub timestamp: i64,
}

#[derive(Debug, Clone)]
pub struct SourcePrice {
    pub source: String,
    pub price: f64,
    pub confidence: f64,
    pub weight: f64,
}

pub struct PriceAggregator {
    pyth_client: PythClient,
    switchboard_client: SwitchboardClient,
    max_deviation_pct: f64,
    min_sources: usize,
    enable_manipulation_detection: bool,
}

impl PriceAggregator {
    pub fn new(
        pyth_client: PythClient,
        switchboard_client: SwitchboardClient,
        max_deviation_pct: f64,
        min_sources: usize,
        enable_manipulation_detection: bool,
    ) -> Self {
        Self {
            pyth_client,
            switchboard_client,
            max_deviation_pct,
            min_sources,
            enable_manipulation_detection,
        }
    }

    /// Aggregate prices from multiple oracle sources
    pub async fn aggregate_price(
        &self,
        symbol: &str,
        pyth_feed_id: &str,
        switchboard_aggregator_id: &str,
    ) -> Result<AggregatedPrice, AggregationError> {
        let mut source_prices = Vec::new();
        let timestamp = chrono::Utc::now().timestamp();

        // Fetch from Pyth
        match self.pyth_client.get_price(symbol, pyth_feed_id).await {
            Ok(pyth_data) => {
                source_prices.push(SourcePrice {
                    source: "Pyth".to_string(),
                    price: pyth_data.price,
                    confidence: pyth_data.confidence,
                    weight: 1.0 / (1.0 + pyth_data.confidence_ratio),
                });
                debug!("Added Pyth price for {}: ${:.2}", symbol, pyth_data.price);
            }
            Err(e) => {
                warn!("Failed to fetch Pyth price for {}: {}", symbol, e);
            }
        }

        // Fetch from Switchboard
        match self.switchboard_client.get_price(symbol, switchboard_aggregator_id).await {
            Ok(sb_data) => {
                source_prices.push(SourcePrice {
                    source: "Switchboard".to_string(),
                    price: sb_data.price,
                    confidence: sb_data.std_deviation,
                    weight: 1.0 / (1.0 + sb_data.confidence_ratio),
                });
                debug!("Added Switchboard price for {}: ${:.2}", symbol, sb_data.price);
            }
            Err(e) => {
                warn!("Failed to fetch Switchboard price for {}: {}", symbol, e);
            }
        }

        // Validate minimum sources
        if source_prices.len() < self.min_sources {
            return Err(AggregationError::InsufficientSources(
                source_prices.len(),
                self.min_sources,
            ));
        }

        if source_prices.is_empty() {
            return Err(AggregationError::NoPricesAvailable);
        }

        // Calculate statistics
        let mut prices: Vec<f64> = source_prices.iter().map(|sp| sp.price).collect();
        prices.sort_by(|a, b| a.partial_cmp(b).unwrap());

        let median_price = self.calculate_median(&prices);
        let mean_price = prices.iter().sum::<f64>() / prices.len() as f64;
        let min_price = prices[0];
        let max_price = prices[prices.len() - 1];

        // Validate price consensus (check deviation from median)
        self.validate_consensus(&source_prices, median_price)?;

        // Detect manipulation attempts
        if self.enable_manipulation_detection {
            self.detect_manipulation(&source_prices, median_price)?;
        }

        // Calculate confidence score based on agreement between sources
        let confidence_score = self.calculate_confidence_score(&source_prices, median_price);

        info!(
            "Aggregated price for {}: ${:.2} (median) from {} sources, confidence: {:.2}%",
            symbol, median_price, source_prices.len(), confidence_score * 100.0
        );

        Ok(AggregatedPrice {
            symbol: symbol.to_string(),
            median_price,
            mean_price,
            min_price,
            max_price,
            num_sources: source_prices.len(),
            source_prices,
            confidence_score,
            timestamp,
        })
    }

    /// Calculate median price (manipulation resistant)
    fn calculate_median(&self, prices: &[f64]) -> f64 {
        let len = prices.len();
        if len % 2 == 0 {
            (prices[len / 2 - 1] + prices[len / 2]) / 2.0
        } else {
            prices[len / 2]
        }
    }

    /// Validate price consensus - all prices should be within max_deviation of median
    fn validate_consensus(
        &self,
        source_prices: &[SourcePrice],
        median_price: f64,
    ) -> Result<(), AggregationError> {
        for source in source_prices {
            let deviation_pct = ((source.price - median_price).abs() / median_price) * 100.0;
            
            if deviation_pct > self.max_deviation_pct {
                warn!(
                    "Price from {} deviates by {:.2}% from median (${:.2} vs ${:.2})",
                    source.source, deviation_pct, source.price, median_price
                );
                return Err(AggregationError::DeviationTooHigh(deviation_pct));
            }
        }
        
        Ok(())
    }

    /// Detect potential manipulation attempts
    fn detect_manipulation(
        &self,
        source_prices: &[SourcePrice],
        median_price: f64,
    ) -> Result<(), AggregationError> {
        // Check for flash crash pattern (sudden large deviation)
        for source in source_prices {
            let deviation_pct = ((source.price - median_price).abs() / median_price) * 100.0;
            
            // If one source deviates significantly while others agree, flag as manipulation
            if deviation_pct > self.max_deviation_pct * 0.8 && source_prices.len() > 2 {
                let other_sources: Vec<_> = source_prices
                    .iter()
                    .filter(|s| s.source != source.source)
                    .collect();
                
                let other_avg = other_sources.iter().map(|s| s.price).sum::<f64>()
                    / other_sources.len() as f64;
                
                let other_deviation = ((other_avg - median_price).abs() / median_price) * 100.0;
                
                if other_deviation < self.max_deviation_pct * 0.2 {
                    let msg = format!(
                        "{} shows abnormal price ${:.2} while others agree near ${:.2}",
                        source.source, source.price, other_avg
                    );
                    warn!("Manipulation detected: {}", msg);
                    return Err(AggregationError::ManipulationDetected(msg));
                }
            }
        }

        // Check for unusual confidence intervals
        for source in source_prices {
            let confidence_pct = (source.confidence / source.price) * 100.0;
            
            if confidence_pct > 5.0 {  // More than 5% confidence interval is suspicious
                warn!(
                    "Unusually high confidence interval from {}: {:.2}%",
                    source.source, confidence_pct
                );
            }
        }

        Ok(())
    }

    /// Calculate confidence score based on agreement between sources
    fn calculate_confidence_score(&self, source_prices: &[SourcePrice], median_price: f64) -> f64 {
        if source_prices.is_empty() {
            return 0.0;
        }

        // Calculate weighted standard deviation
        let total_weight: f64 = source_prices.iter().map(|s| s.weight).sum();
        let weighted_variance: f64 = source_prices
            .iter()
            .map(|s| {
                let diff = s.price - median_price;
                s.weight * diff * diff
            })
            .sum::<f64>()
            / total_weight;

        let std_dev = weighted_variance.sqrt();
        let coefficient_of_variation = std_dev / median_price;

        // Convert to confidence score (lower CV = higher confidence)
        // CV of 0% = 100% confidence, CV of 1% = ~90% confidence
        let confidence = 1.0 - (coefficient_of_variation * 10.0).min(1.0);
        confidence.max(0.0).min(1.0)
    }

    /// Calculate Time-Weighted Average Price (TWAP)
    pub fn calculate_twap(&self, historical_prices: &[TimestampedPrice]) -> Option<f64> {
        if historical_prices.len() < 2 {
            return None;
        }

        let mut total_weighted_price = 0.0;
        let mut total_duration = 0.0;

        for window in historical_prices.windows(2) {
            let duration = (window[1].timestamp - window[0].timestamp) as f64;
            total_weighted_price += window[0].price * duration;
            total_duration += duration;
        }

        if total_duration > 0.0 {
            Some(total_weighted_price / total_duration)
        } else {
            None
        }
    }

    /// Calculate Exponentially Weighted Moving Average (EWMA)
    pub fn calculate_ewma(&self, historical_prices: &[f64], alpha: f64) -> Option<f64> {
        if historical_prices.is_empty() {
            return None;
        }

        let mut ewma = historical_prices[0];
        for price in &historical_prices[1..] {
            ewma = alpha * price + (1.0 - alpha) * ewma;
        }

        Some(ewma)
    }
}

#[derive(Debug, Clone)]
pub struct TimestampedPrice {
    pub price: f64,
    pub timestamp: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_calculate_median_odd() {
        let aggregator = create_test_aggregator();
        let prices = vec![100.0, 102.0, 101.0, 103.0, 99.0];
        let mut sorted = prices.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        
        let median = aggregator.calculate_median(&sorted);
        assert_eq!(median, 101.0);
    }

    #[test]
    fn test_calculate_median_even() {
        let aggregator = create_test_aggregator();
        let prices = vec![99.0, 100.0, 102.0, 103.0];
        
        let median = aggregator.calculate_median(&prices);
        assert_eq!(median, 101.0);
    }

    #[test]
    fn test_validate_consensus_pass() {
        let aggregator = create_test_aggregator();
        let source_prices = vec![
            SourcePrice {
                source: "Pyth".to_string(),
                price: 100.0,
                confidence: 0.5,
                weight: 1.0,
            },
            SourcePrice {
                source: "Switchboard".to_string(),
                price: 100.5,
                confidence: 0.3,
                weight: 1.0,
            },
        ];
        
        let result = aggregator.validate_consensus(&source_prices, 100.25);
        assert!(result.is_ok());
    }

    #[test]
    fn test_validate_consensus_fail() {
        let aggregator = create_test_aggregator();
        let source_prices = vec![
            SourcePrice {
                source: "Pyth".to_string(),
                price: 100.0,
                confidence: 0.5,
                weight: 1.0,
            },
            SourcePrice {
                source: "Switchboard".to_string(),
                price: 105.0,
                confidence: 0.3,
                weight: 1.0,
            },
        ];
        
        let result = aggregator.validate_consensus(&source_prices, 100.0);
        assert!(result.is_err());
    }

    fn create_test_aggregator() -> PriceAggregator {
        let pyth_client = PythClient::new("http://localhost:8899", 0.01, 30);
        let switchboard_client = SwitchboardClient::new("http://localhost:8899", 0.01, 30);
        
        PriceAggregator::new(
            pyth_client,
            switchboard_client,
            1.0,  // 1% max deviation
            2,
            true,
        )
    }
}
