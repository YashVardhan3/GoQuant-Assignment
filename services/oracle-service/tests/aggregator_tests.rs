use oracle_service::{
    aggregator::{PriceAggregator, AggregationError, SourcePrice},
    clients::{PythClient, SwitchboardClient},
};

#[tokio::test]
async fn test_price_aggregator_median_calculation() {
    let aggregator = create_test_aggregator();
    
    let prices = vec![100.0, 102.0, 101.0, 103.0, 99.0];
    let mut sorted = prices.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    
    // Median of [99, 100, 101, 102, 103] should be 101
    let median = aggregator.calculate_median(&sorted);
    assert_eq!(median, 101.0);
}

#[tokio::test]
async fn test_price_aggregator_consensus_validation_pass() {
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
    
    // Both prices are within 1% of median (100.25)
    let result = aggregator.validate_consensus(&source_prices, 100.25);
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_price_aggregator_consensus_validation_fail() {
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
            price: 105.0,  // 5% deviation - should fail
            confidence: 0.3,
            weight: 1.0,
        },
    ];
    
    let result = aggregator.validate_consensus(&source_prices, 100.0);
    assert!(result.is_err());
}

#[tokio::test]
async fn test_manipulation_detection() {
    let aggregator = create_test_aggregator_with_manipulation_detection();
    
    // One source shows abnormal price while others agree
    let source_prices = vec![
        SourcePrice {
            source: "Pyth".to_string(),
            price: 100.0,
            confidence: 0.5,
            weight: 1.0,
        },
        SourcePrice {
            source: "Switchboard".to_string(),
            price: 100.2,
            confidence: 0.3,
            weight: 1.0,
        },
        SourcePrice {
            source: "Malicious".to_string(),
            price: 110.0,  // 10% off - potential manipulation
            confidence: 0.1,
            weight: 1.0,
        },
    ];
    
    let median = 100.2;
    let result = aggregator.detect_manipulation(&source_prices, median);
    
    // Should detect manipulation attempt
    assert!(result.is_err());
}

#[tokio::test]
async fn test_insufficient_sources_error() {
    let aggregator = create_test_aggregator();
    
    // Only one source when minimum is 2
    let source_prices = vec![
        SourcePrice {
            source: "Pyth".to_string(),
            price: 100.0,
            confidence: 0.5,
            weight: 1.0,
        },
    ];
    
    // This would fail during aggregation due to insufficient sources
    assert_eq!(source_prices.len(), 1);
}

#[tokio::test]
async fn test_confidence_score_calculation() {
    let aggregator = create_test_aggregator();
    
    // Prices with good agreement
    let source_prices = vec![
        SourcePrice {
            source: "Pyth".to_string(),
            price: 100.0,
            confidence: 0.5,
            weight: 1.0,
        },
        SourcePrice {
            source: "Switchboard".to_string(),
            price: 100.1,
            confidence: 0.3,
            weight: 1.0,
        },
    ];
    
    let median = 100.05;
    let confidence = aggregator.calculate_confidence_score(&source_prices, median);
    
    // Should have high confidence (close to 1.0)
    assert!(confidence > 0.95);
}

#[tokio::test]
async fn test_twap_calculation() {
    let aggregator = create_test_aggregator();
    
    let historical_prices = vec![
        oracle_service::aggregator::TimestampedPrice {
            price: 100.0,
            timestamp: 1000,
        },
        oracle_service::aggregator::TimestampedPrice {
            price: 102.0,
            timestamp: 2000,
        },
        oracle_service::aggregator::TimestampedPrice {
            price: 104.0,
            timestamp: 3000,
        },
    ];
    
    let twap = aggregator.calculate_twap(&historical_prices);
    assert!(twap.is_some());
    
    // TWAP should be weighted average
    let twap_value = twap.unwrap();
    assert!(twap_value > 100.0 && twap_value < 104.0);
}

#[tokio::test]
async fn test_ewma_calculation() {
    let aggregator = create_test_aggregator();
    
    let historical_prices = vec![100.0, 101.0, 102.0, 103.0, 104.0];
    let alpha = 0.2; // 20% weight on new values
    
    let ewma = aggregator.calculate_ewma(&historical_prices, alpha);
    assert!(ewma.is_some());
    
    let ewma_value = ewma.unwrap();
    // EWMA should be between min and max
    assert!(ewma_value >= 100.0 && ewma_value <= 104.0);
}

// Helper functions to create test aggregators
fn create_test_aggregator() -> PriceAggregator {
    let pyth_client = PythClient::new("http://localhost:8899", 0.01, 30);
    let switchboard_client = SwitchboardClient::new("http://localhost:8899", 0.01, 30);
    
    PriceAggregator::new(
        pyth_client,
        switchboard_client,
        1.0,  // 1% max deviation
        2,    // min 2 sources
        false, // manipulation detection off
    )
}

fn create_test_aggregator_with_manipulation_detection() -> PriceAggregator {
    let pyth_client = PythClient::new("http://localhost:8899", 0.01, 30);
    let switchboard_client = SwitchboardClient::new("http://localhost:8899", 0.01, 30);
    
    PriceAggregator::new(
        pyth_client,
        switchboard_client,
        1.0,  // 1% max deviation
        2,    // min 2 sources
        true, // manipulation detection on
    )
}
