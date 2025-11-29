use oracle_service::cache::{CachedPrice, PriceCache};
use oracle_service::aggregator::{AggregatedPrice, SourcePrice};

#[tokio::test]
#[ignore] // Requires Redis and PostgreSQL running
async fn test_cache_initialization() {
    let cache = PriceCache::new(
        "redis://localhost:6379",
        "postgresql://postgres:password@localhost:5432/oracle_test",
        300,
    )
    .await;

    assert!(cache.is_ok());
}

#[tokio::test]
#[ignore] // Requires Redis and PostgreSQL running
async fn test_store_and_retrieve_price() {
    let cache = create_test_cache().await;
    
    let agg_price = create_test_aggregated_price("BTC/USD", 50000.0);
    
    // Store price
    let store_result = cache.store_price(&agg_price).await;
    assert!(store_result.is_ok());
    
    // Retrieve price
    let retrieved = cache.get_price("BTC/USD").await;
    assert!(retrieved.is_ok());
    
    let cached = retrieved.unwrap();
    assert_eq!(cached.symbol, "BTC/USD");
    assert!((cached.price - 50000.0).abs() < 0.01);
}

#[tokio::test]
#[ignore] // Requires Redis and PostgreSQL running
async fn test_get_all_prices() {
    let cache = create_test_cache().await;
    
    // Store multiple prices
    let symbols = vec![
        ("BTC/USD", 50000.0),
        ("ETH/USD", 3000.0),
        ("SOL/USD", 150.0),
    ];
    
    for (symbol, price) in &symbols {
        let agg_price = create_test_aggregated_price(symbol, *price);
        cache.store_price(&agg_price).await.unwrap();
    }
    
    // Retrieve all prices
    let all_prices = cache.get_all_prices().await;
    assert!(all_prices.is_ok());
    
    let prices = all_prices.unwrap();
    assert!(prices.len() >= symbols.len());
}

#[tokio::test]
#[ignore] // Requires PostgreSQL running
async fn test_price_history() {
    let cache = create_test_cache().await;
    
    // Store multiple price updates
    for i in 0..10 {
        let price = 50000.0 + (i as f64 * 10.0);
        let agg_price = create_test_aggregated_price("BTC/USD", price);
        cache.store_price(&agg_price).await.unwrap();
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    }
    
    // Retrieve history
    let history = cache.get_price_history("BTC/USD", 10).await;
    assert!(history.is_ok());
    
    let records = history.unwrap();
    assert!(records.len() > 0);
    assert_eq!(records[0].symbol, "BTC/USD");
}

#[tokio::test]
#[ignore] // Requires Redis and PostgreSQL running
async fn test_price_subscription() {
    let cache = create_test_cache().await;
    
    // Subscribe to price updates
    let mut rx = cache.subscribe();
    
    // Store a price (this should trigger a broadcast)
    let agg_price = create_test_aggregated_price("BTC/USD", 50000.0);
    cache.store_price(&agg_price).await.unwrap();
    
    // Try to receive the update (with timeout)
    let result = tokio::time::timeout(
        tokio::time::Duration::from_secs(1),
        rx.recv()
    ).await;
    
    assert!(result.is_ok());
    let update = result.unwrap().unwrap();
    assert_eq!(update.symbol, "BTC/USD");
}

#[tokio::test]
#[ignore] // Requires Redis and PostgreSQL running
async fn test_cache_stats() {
    let cache = create_test_cache().await;
    
    // Store some prices
    for i in 0..5 {
        let symbol = format!("TEST{}/USD", i);
        let agg_price = create_test_aggregated_price(&symbol, 100.0);
        cache.store_price(&agg_price).await.unwrap();
    }
    
    // Get stats
    let stats = cache.get_stats().await;
    assert!(stats.is_ok());
    
    let stats_data = stats.unwrap();
    assert!(stats_data.cached_symbols >= 5);
}

#[tokio::test]
#[ignore] // Requires Redis and PostgreSQL running
async fn test_health_check() {
    let cache = create_test_cache().await;
    
    let health = cache.health_check().await;
    assert!(health.is_ok());
}

// Helper functions
async fn create_test_cache() -> PriceCache {
    PriceCache::new(
        "redis://localhost:6379",
        "postgresql://postgres:password@localhost:5432/oracle_test",
        300,
    )
    .await
    .expect("Failed to create test cache")
}

fn create_test_aggregated_price(symbol: &str, price: f64) -> AggregatedPrice {
    AggregatedPrice {
        symbol: symbol.to_string(),
        median_price: price,
        mean_price: price,
        min_price: price - 1.0,
        max_price: price + 1.0,
        num_sources: 2,
        source_prices: vec![
            SourcePrice {
                source: "Pyth".to_string(),
                price,
                confidence: 0.5,
                weight: 1.0,
            },
            SourcePrice {
                source: "Switchboard".to_string(),
                price: price + 0.1,
                confidence: 0.3,
                weight: 1.0,
            },
        ],
        confidence_score: 0.98,
        timestamp: chrono::Utc::now().timestamp(),
    }
}
