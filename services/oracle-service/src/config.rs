use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    pub solana: SolanaConfig,
    pub database: DatabaseConfig,
    pub redis: RedisConfig,
    pub service: ServiceConfig,
    pub oracle: OracleConfig,
    pub symbols: HashMap<String, SymbolConfig>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SolanaConfig {
    pub rpc_url: String,
    pub ws_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    pub url: String,
    pub pool_size: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RedisConfig {
    pub url: String,
    pub pool_size: u32,
    pub cache_ttl_secs: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServiceConfig {
    pub host: String,
    pub port: u16,
    pub price_update_interval_ms: u64,
    pub max_price_staleness_secs: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OracleConfig {
    pub max_confidence_bps: u64,
    pub max_deviation_bps: u64,
    pub min_sources: usize,
    pub enable_manipulation_detection: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SymbolConfig {
    pub pyth_feed_id: String,
    pub switchboard_aggregator_id: String,
}

impl Config {
    pub fn from_env() -> Result<Self, config::ConfigError> {
        dotenv::dotenv().ok();

        let settings = config::Config::builder()
            .set_default("service.host", "0.0.0.0")?
            .set_default("service.port", 8080)?
            .set_default("service.price_update_interval_ms", 500)?
            .set_default("service.max_price_staleness_secs", 30)?
            .set_default("oracle.max_confidence_bps", 100)?
            .set_default("oracle.max_deviation_bps", 100)?
            .set_default("oracle.min_sources", 2)?
            .set_default("oracle.enable_manipulation_detection", true)?
            .set_default("redis.pool_size", 10)?
            .set_default("redis.cache_ttl_secs", 300)?
            .set_default("database.pool_size", 10)?
            .add_source(config::Environment::default().separator("__"))
            .build()?;

        settings.try_deserialize()
    }
}
