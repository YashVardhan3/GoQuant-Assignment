use crate::aggregator::AggregatedPrice;
use redis::{aio::ConnectionManager, AsyncCommands, RedisError};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;
use thiserror::Error;
use tokio::sync::broadcast;
use tracing::{debug, error, info, warn};

#[derive(Debug, Error)]
pub enum CacheError {
    #[error("Redis error: {0}")]
    RedisError(#[from] RedisError),
    
    #[error("Database error: {0}")]
    DatabaseError(#[from] sqlx::Error),
    
    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),
    
    #[error("Price not found in cache")]
    PriceNotFound,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedPrice {
    pub symbol: String,
    pub price: f64,
    pub confidence_score: f64,
    pub num_sources: usize,
    pub timestamp: i64,
    pub cached_at: i64,
}

impl From<&AggregatedPrice> for CachedPrice {
    fn from(agg_price: &AggregatedPrice) -> Self {
        Self {
            symbol: agg_price.symbol.clone(),
            price: agg_price.median_price,
            confidence_score: agg_price.confidence_score,
            num_sources: agg_price.num_sources,
            timestamp: agg_price.timestamp,
            cached_at: chrono::Utc::now().timestamp(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceUpdate {
    pub symbol: String,
    pub price: f64,
    pub timestamp: i64,
    pub confidence_score: f64,
}

pub struct PriceCache {
    redis_manager: ConnectionManager,
    pg_pool: PgPool,
    price_tx: broadcast::Sender<PriceUpdate>,
    cache_ttl_secs: u64,
}

impl PriceCache {
    /// Initialize price cache with Redis and PostgreSQL
    pub async fn new(
        redis_url: &str,
        database_url: &str,
        cache_ttl_secs: u64,
    ) -> Result<Self, CacheError> {
        // Initialize Redis connection
        let client = redis::Client::open(redis_url)?;
        let redis_manager = ConnectionManager::new(client).await?;
        
        info!("Connected to Redis at {}", redis_url);

        // Initialize PostgreSQL connection pool
        let pg_pool = PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(5))
            .connect(database_url)
            .await?;
        
        info!("Connected to PostgreSQL database");

        // Create broadcast channel for price updates (capacity: 1000)
        let (price_tx, _) = broadcast::channel(1000);

        Ok(Self {
            redis_manager,
            pg_pool,
            price_tx,
            cache_ttl_secs,
        })
    }

    /// Store aggregated price in cache and database
    pub async fn store_price(&self, agg_price: &AggregatedPrice) -> Result<(), CacheError> {
        let cached_price = CachedPrice::from(agg_price);
        
        // Store in Redis
        self.store_in_redis(&cached_price).await?;
        
        // Store in PostgreSQL
        self.store_in_database(agg_price).await?;
        
        // Publish update to subscribers
        let update = PriceUpdate {
            symbol: agg_price.symbol.clone(),
            price: agg_price.median_price,
            timestamp: agg_price.timestamp,
            confidence_score: agg_price.confidence_score,
        };
        
        // Ignore error if no receivers
        let _ = self.price_tx.send(update);
        
        debug!("Stored price for {} in cache and database", agg_price.symbol);
        
        Ok(())
    }

    /// Store price in Redis with TTL
    async fn store_in_redis(&self, cached_price: &CachedPrice) -> Result<(), CacheError> {
        let mut conn = self.redis_manager.clone();
        let key = format!("price:{}", cached_price.symbol);
        let value = serde_json::to_string(cached_price)?;
        
        conn.set_ex(&key, value, self.cache_ttl_secs).await?;
        
        // Also store in sorted set for quick retrieval of all prices
        let score = cached_price.timestamp as f64;
        conn.zadd("prices:all", &cached_price.symbol, score).await?;
        
        Ok(())
    }

    /// Store price history in PostgreSQL
    async fn store_in_database(&self, agg_price: &AggregatedPrice) -> Result<(), CacheError> {
        sqlx::query!(
            r#"
            INSERT INTO price_history (
                symbol, price, median_price, mean_price, min_price, max_price,
                num_sources, confidence_score, timestamp
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, to_timestamp($9))
            "#,
            agg_price.symbol,
            agg_price.median_price,
            agg_price.median_price,
            agg_price.mean_price,
            agg_price.min_price,
            agg_price.max_price,
            agg_price.num_sources as i32,
            agg_price.confidence_score,
            agg_price.timestamp as f64,
        )
        .execute(&self.pg_pool)
        .await?;

        // Store individual source prices
        for source in &agg_price.source_prices {
            sqlx::query!(
                r#"
                INSERT INTO source_prices (
                    symbol, source, price, confidence, weight, timestamp
                )
                VALUES ($1, $2, $3, $4, $5, to_timestamp($6))
                "#,
                agg_price.symbol,
                source.source,
                source.price,
                source.confidence,
                source.weight,
                agg_price.timestamp as f64,
            )
            .execute(&self.pg_pool)
            .await?;
        }

        Ok(())
    }

    /// Get current price from cache
    pub async fn get_price(&self, symbol: &str) -> Result<CachedPrice, CacheError> {
        let mut conn = self.redis_manager.clone();
        let key = format!("price:{}", symbol);
        
        let value: Option<String> = conn.get(&key).await?;
        
        match value {
            Some(json) => {
                let cached_price: CachedPrice = serde_json::from_str(&json)?;
                Ok(cached_price)
            }
            None => Err(CacheError::PriceNotFound),
        }
    }

    /// Get all cached prices
    pub async fn get_all_prices(&self) -> Result<Vec<CachedPrice>, CacheError> {
        let mut conn = self.redis_manager.clone();
        
        // Get all symbols from sorted set
        let symbols: Vec<String> = conn.zrange("prices:all", 0, -1).await?;
        
        let mut prices = Vec::new();
        for symbol in symbols {
            if let Ok(price) = self.get_price(&symbol).await {
                prices.push(price);
            }
        }
        
        Ok(prices)
    }

    /// Get price history from database
    pub async fn get_price_history(
        &self,
        symbol: &str,
        limit: i64,
    ) -> Result<Vec<HistoricalPrice>, CacheError> {
        let records = sqlx::query_as!(
            HistoricalPrice,
            r#"
            SELECT 
                symbol,
                price,
                confidence_score,
                num_sources,
                EXTRACT(EPOCH FROM timestamp)::bigint as "timestamp!"
            FROM price_history
            WHERE symbol = $1
            ORDER BY timestamp DESC
            LIMIT $2
            "#,
            symbol,
            limit,
        )
        .fetch_all(&self.pg_pool)
        .await?;

        Ok(records)
    }

    /// Subscribe to price updates
    pub fn subscribe(&self) -> broadcast::Receiver<PriceUpdate> {
        self.price_tx.subscribe()
    }

    /// Get cache statistics
    pub async fn get_stats(&self) -> Result<CacheStats, CacheError> {
        let mut conn = self.redis_manager.clone();
        
        let total_symbols: i64 = conn.zcard("prices:all").await?;
        
        let total_records: i64 = sqlx::query_scalar!(
            "SELECT COUNT(*) FROM price_history"
        )
        .fetch_one(&self.pg_pool)
        .await?
        .unwrap_or(0);

        Ok(CacheStats {
            cached_symbols: total_symbols as usize,
            total_historical_records: total_records as usize,
        })
    }

    /// Clear old price history (retention policy)
    pub async fn cleanup_old_prices(&self, retention_days: i32) -> Result<u64, CacheError> {
        let deleted = sqlx::query!(
            r#"
            DELETE FROM price_history
            WHERE timestamp < NOW() - INTERVAL '1 day' * $1
            "#,
            retention_days,
        )
        .execute(&self.pg_pool)
        .await?
        .rows_affected();

        info!("Cleaned up {} old price records", deleted);
        Ok(deleted)
    }

    /// Health check
    pub async fn health_check(&self) -> Result<(), CacheError> {
        // Test Redis connection
        let mut conn = self.redis_manager.clone();
        let _: String = redis::cmd("PING").query_async(&mut conn).await?;
        
        // Test PostgreSQL connection
        sqlx::query!("SELECT 1 as one")
            .fetch_one(&self.pg_pool)
            .await?;
        
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoricalPrice {
    pub symbol: String,
    pub price: f64,
    pub confidence_score: f64,
    pub num_sources: i32,
    pub timestamp: i64,
}

#[derive(Debug, Serialize)]
pub struct CacheStats {
    pub cached_symbols: usize,
    pub total_historical_records: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore] // Requires Redis and PostgreSQL
    async fn test_cache_initialization() {
        let cache = PriceCache::new(
            "redis://localhost:6379",
            "postgresql://postgres:password@localhost:5432/test_db",
            300,
        )
        .await;

        assert!(cache.is_ok());
    }
}
