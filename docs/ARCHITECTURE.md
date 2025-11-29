# Oracle Integration & Price Feed System

## System Architecture

### Overview

The Oracle Integration & Price Feed System is a critical infrastructure component for perpetual futures DEX that provides reliable, manipulation-resistant price data for mark price calculation, funding rates, and liquidations.

```
┌─────────────────────────────────────────────────────────────────┐
│                         Oracle Sources                          │
├──────────────────────────┬──────────────────────────────────────┤
│      Pyth Network        │        Switchboard Oracle            │
│   (WebSocket/RPC)        │         (Solana RPC)                 │
└────────────┬─────────────┴──────────────────┬──────────────────┘
             │                                 │
             └────────────┬────────────────────┘
                          │
                 ┌────────▼────────┐
                 │ Oracle Manager  │
                 │  - PythClient   │
                 │  - SBClient     │
                 └────────┬────────┘
                          │
                 ┌────────▼────────┐
                 │ Price Aggregator│
                 │  - Consensus    │
                 │  - Validation   │
                 │  - Detection    │
                 └────────┬────────┘
                          │
              ┌───────────┴───────────┐
              │                       │
     ┌────────▼────────┐    ┌────────▼────────┐
     │  Redis Cache    │    │   PostgreSQL    │
     │  (Fast Access)  │    │   (History)     │
     └────────┬────────┘    └────────┬────────┘
              │                       │
              └───────────┬───────────┘
                          │
                 ┌────────▼────────┐
                 │   API Server    │
                 │  - REST API     │
                 │  - WebSocket    │
                 └─────────────────┘
```

### Components

#### 1. Solana Smart Contract (Anchor Program)

**Location**: `programs/oracle-program/src/lib.rs`

**Key Features**:
- Read Pyth price feeds with validation
- Read Switchboard aggregators with validation
- Price consensus validation
- Configurable oracle parameters per symbol

**Account Structures**:
```rust
pub struct OracleConfig {
    pub authority: Pubkey,
    pub symbol: String,
    pub pyth_feed: Pubkey,
    pub switchboard_aggregator: Pubkey,
    pub max_staleness: i64,
    pub max_confidence: u64,
    pub max_deviation: u64,
    pub is_active: bool,
}

pub struct PriceData {
    pub price: i64,
    pub confidence: u64,
    pub expo: i32,
    pub timestamp: i64,
    pub source: PriceSource,
}
```

#### 2. Oracle Clients

**Pyth Client** (`src/clients/pyth_client.rs`):
- Fetches price feeds from Pyth Network
- Validates price staleness (< 30 seconds)
- Validates confidence intervals
- Handles price normalization

**Switchboard Client** (`src/clients/switchboard_client.rs`):
- Fetches aggregator data from Switchboard
- Validates oracle rounds
- Extracts consensus prices
- Monitors oracle health

#### 3. Price Aggregator

**Location**: `src/aggregator.rs`

**Key Features**:
- **Median Calculation**: Manipulation-resistant price aggregation
- **Consensus Validation**: Ensures prices are within acceptable deviation (1%)
- **Manipulation Detection**: Detects anomalous price behavior
- **Advanced Metrics**: TWAP, EWMA calculations
- **Confidence Scoring**: Weights sources by reliability

**Aggregation Flow**:
1. Fetch prices from all sources in parallel
2. Calculate median (manipulation resistant)
3. Validate each source is within max deviation
4. Detect manipulation attempts
5. Calculate confidence score
6. Return validated consensus price

#### 4. Cache & Storage

**Redis Cache** (`src/cache.rs`):
- Fast price lookups (< 1ms)
- TTL-based expiration (5 minutes)
- Pub/Sub for real-time updates
- Sorted sets for efficient queries

**PostgreSQL Database**:
- Complete price history
- Source-level price tracking
- Oracle health metrics
- Manipulation event logs
- Analytics and reporting

#### 5. REST API & WebSocket

**Endpoints**:
```
GET  /health                    - Health check
GET  /oracle/price/:symbol      - Current price
GET  /oracle/prices             - All prices
GET  /oracle/history/:symbol    - Price history
GET  /oracle/stats              - System statistics
WS   /ws/prices                 - Real-time all prices
WS   /ws/prices/:symbol         - Real-time symbol price
```

## Oracle Integration

### Pyth Network Integration

**Price Feed Structure**:
```rust
pub async fn get_price(&self, symbol: &str, price_feed_id: &str) 
    -> Result<PythPriceData, PythError> 
{
    // 1. Fetch account data
    let account = self.rpc_client.get_account(&price_feed_pubkey)?;
    
    // 2. Parse Pyth price feed
    let price_feed = load_price_feed_from_account_info(&pubkey, &account)?;
    
    // 3. Get current price
    let price_data = price_feed.get_current_price()?;
    
    // 4. Validate staleness
    if age_secs > self.max_staleness_secs {
        return Err(PythError::PriceStale);
    }
    
    // 5. Validate confidence
    if confidence_ratio > self.max_confidence_ratio {
        return Err(PythError::ConfidenceTooHigh);
    }
    
    Ok(price_data)
}
```

**Pyth Price Feed IDs** (Mainnet):
- BTC/USD: `GVXRSBjFk6e6J3NbVPXohDJetcTjaeeuykUpbQF8UoMU`
- ETH/USD: `JBu1AL4obBcCMqKBBxhpWCNUt136ijcuMZLFvTP7iWdB`
- SOL/USD: `H6ARHf6YXhGYeQfUzQNGk6rDNnLBQKrenN712K4AQJEG`

### Switchboard Integration

**Aggregator Structure**:
```rust
pub async fn get_price(&self, symbol: &str, aggregator_id: &str) 
    -> Result<SwitchboardPriceData, SwitchboardError> 
{
    // 1. Fetch account data
    let account = self.rpc_client.get_account(&aggregator_pubkey)?;
    
    // 2. Deserialize aggregator
    let aggregator = AggregatorAccountData::new(&account)?;
    
    // 3. Get latest result
    let result = aggregator.get_result()?;
    
    // 4. Validate staleness
    if age_secs > self.max_staleness_secs {
        return Err(SwitchboardError::PriceStale);
    }
    
    // 5. Get consensus data
    let std_dev = aggregator.latest_confirmed_round.std_deviation;
    let num_oracles = aggregator.num_success;
    
    Ok(price_data)
}
```

## Price Validation & Security

### Consensus Validation

**Deviation Check**:
```rust
for price in &source_prices {
    let deviation_pct = ((price - median).abs() / median) * 100.0;
    
    if deviation_pct > max_deviation_pct {
        return Err(AggregationError::DeviationTooHigh(deviation_pct));
    }
}
```

### Manipulation Detection

**Flash Crash Detection**:
- Identifies single source with large deviation
- Compares against consensus of other sources
- Flags anomalies exceeding threshold

**Confidence Interval Analysis**:
- Monitors unusually high confidence intervals (> 5%)
- Tracks sudden changes in price volatility
- Logs suspicious patterns

**Rate of Change Limits**:
- Detects price changes > 5% between updates
- Logs large price movements
- Triggers alerts for investigation

### Failover Mechanisms

**Source Prioritization**:
1. Use all available sources if healthy
2. Fall back to single source if one fails
3. Require minimum 2 sources for production
4. Circuit breaker for consistently failing sources

**Staleness Handling**:
- Maximum staleness: 30 seconds
- Automatic source exclusion if stale
- Fallback to cached price (max 5 minutes old)
- Alert system for extended outages

## Database Schema

### Core Tables

**price_history**:
```sql
CREATE TABLE price_history (
    id BIGSERIAL PRIMARY KEY,
    symbol VARCHAR(32) NOT NULL,
    price DOUBLE PRECISION NOT NULL,
    median_price DOUBLE PRECISION NOT NULL,
    mean_price DOUBLE PRECISION NOT NULL,
    min_price DOUBLE PRECISION NOT NULL,
    max_price DOUBLE PRECISION NOT NULL,
    num_sources INTEGER NOT NULL,
    confidence_score DOUBLE PRECISION NOT NULL,
    timestamp TIMESTAMP NOT NULL,
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);
```

**source_prices**:
```sql
CREATE TABLE source_prices (
    id BIGSERIAL PRIMARY KEY,
    symbol VARCHAR(32) NOT NULL,
    source VARCHAR(32) NOT NULL,
    price DOUBLE PRECISION NOT NULL,
    confidence DOUBLE PRECISION NOT NULL,
    weight DOUBLE PRECISION NOT NULL,
    timestamp TIMESTAMP NOT NULL
);
```

**manipulation_events**:
```sql
CREATE TABLE manipulation_events (
    id BIGSERIAL PRIMARY KEY,
    symbol VARCHAR(32) NOT NULL,
    event_type VARCHAR(32) NOT NULL,
    description TEXT NOT NULL,
    severity VARCHAR(16) NOT NULL,
    source_prices JSONB,
    timestamp TIMESTAMP NOT NULL
);
```

### Materialized Views

**price_analytics_hourly**:
```sql
CREATE MATERIALIZED VIEW price_analytics_hourly AS
SELECT 
    symbol,
    DATE_TRUNC('hour', timestamp) as hour,
    AVG(price) as avg_price,
    MIN(price) as min_price,
    MAX(price) as max_price,
    STDDEV(price) as std_dev,
    AVG(confidence_score) as avg_confidence
FROM price_history
GROUP BY symbol, DATE_TRUNC('hour', timestamp);
```

## Performance Metrics

### Target Metrics

- **Price Update Latency**: < 500ms from oracle to API
- **API Response Time**: < 50ms (cached), < 200ms (database)
- **Cache Hit Rate**: > 95%
- **WebSocket Latency**: < 100ms for price updates
- **Throughput**: 1000+ price queries per second
- **Uptime**: 99.99% availability

### Optimization Strategies

**Redis Caching**:
- In-memory storage for hot data
- TTL-based expiration (5 minutes)
- Pub/Sub for real-time distribution
- Connection pooling (10 connections)

**Database Optimization**:
- Indexed queries (symbol, timestamp)
- Materialized views for analytics
- Connection pooling (10 connections)
- Automated cleanup of old data (retention: 90 days)

**Parallel Processing**:
- Concurrent oracle fetching
- Async/await throughout
- Non-blocking I/O operations

## Monitoring & Alerting

### Health Checks

**System Health**:
```rust
pub async fn health_check(&self) -> Result<HealthStatus> {
    // Test Redis
    redis.ping().await?;
    
    // Test PostgreSQL
    db.query("SELECT 1").await?;
    
    // Test Oracle Sources
    let pyth_healthy = pyth_client.test_connection().await.is_ok();
    let sb_healthy = switchboard_client.test_connection().await.is_ok();
    
    Ok(HealthStatus { ... })
}
```

### Metrics

**Tracked Metrics**:
- Price update frequency per symbol
- Oracle source reliability (uptime %)
- Cache hit/miss ratios
- API request latency (p50, p95, p99)
- WebSocket connection count
- Database query performance

### Alerts

**Alert Conditions**:
- Oracle source down > 5 minutes
- Price staleness > 60 seconds
- Manipulation detected
- Large price movement (> 5%)
- Cache failure
- Database connection issues
- High API error rate (> 1%)

## Deployment Guide

### Prerequisites

1. **Rust Environment**:
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
rustup install 1.75.0
```

2. **Solana CLI**:
```bash
sh -c "$(curl -sSfL https://release.solana.com/v1.17.0/install)"
```

3. **Anchor Framework**:
```bash
cargo install --git https://github.com/coral-xyz/anchor avm --locked --force
avm install 0.29.0
avm use 0.29.0
```

4. **PostgreSQL**:
```bash
# Install PostgreSQL 15+
# Create database
createdb oracle_db
```

5. **Redis**:
```bash
# Install Redis 7+
# Start Redis server
redis-server
```

### Smart Contract Deployment

1. **Build Program**:
```bash
cd programs/oracle-program
anchor build
```

2. **Deploy to Devnet**:
```bash
anchor deploy --provider.cluster devnet
```

3. **Initialize Oracle Config**:
```bash
anchor run initialize-config
```

### Backend Service Deployment

1. **Configure Environment**:
```bash
cp .env.example .env
# Edit .env with your configuration
```

2. **Run Database Migrations**:
```bash
psql -d oracle_db -f migrations/001_initial_schema.sql
psql -d oracle_db -f migrations/002_performance_enhancements.sql
```

3. **Build Service**:
```bash
cd services/oracle-service
cargo build --release
```

4. **Run Service**:
```bash
./target/release/oracle-service
```

### Docker Deployment

```dockerfile
FROM rust:1.75 as builder
WORKDIR /app
COPY . .
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y libssl3 ca-certificates
COPY --from=builder /app/target/release/oracle-service /usr/local/bin/
CMD ["oracle-service"]
```

```bash
docker build -t oracle-service .
docker run -p 8080:8080 --env-file .env oracle-service
```

### Configuration

**config.toml**:
```toml
[solana]
rpc_url = "https://api.mainnet-beta.solana.com"
ws_url = "wss://api.mainnet-beta.solana.com"

[service]
host = "0.0.0.0"
port = 8080
price_update_interval_ms = 500
max_price_staleness_secs = 30

[oracle]
max_confidence_bps = 100  # 1%
max_deviation_bps = 100   # 1%
min_sources = 2
enable_manipulation_detection = true

[symbols.BTC_USD]
pyth_feed_id = "GVXRSBjFk6e6J3NbVPXohDJetcTjaeeuykUpbQF8UoMU"
switchboard_aggregator_id = "..."
```

## Testing

### Unit Tests

```bash
cd services/oracle-service
cargo test --lib
```

### Integration Tests

```bash
# Requires Redis and PostgreSQL running
cargo test --test '*' -- --ignored
```

### Smart Contract Tests

```bash
cd programs/oracle-program
anchor test
```

## API Documentation

### REST API

**Get Current Price**:
```http
GET /oracle/price/BTC_USD
Response: {
  "symbol": "BTC_USD",
  "price": 50000.00,
  "confidence_score": 0.98,
  "num_sources": 2,
  "timestamp": 1234567890,
  "cached_at": 1234567895
}
```

**Get Price History**:
```http
GET /oracle/history/BTC_USD?limit=100
Response: {
  "symbol": "BTC_USD",
  "history": [...],
  "count": 100
}
```

### WebSocket API

**Subscribe to All Prices**:
```javascript
const ws = new WebSocket('ws://localhost:8080/ws/prices');
ws.onmessage = (event) => {
  const update = JSON.parse(event.data);
  console.log(update);
};
```

**Subscribe to Symbol**:
```javascript
const ws = new WebSocket('ws://localhost:8080/ws/prices/BTC_USD');
```

## Troubleshooting

### Common Issues

**1. Price Staleness**:
- Check oracle source health
- Verify RPC connection
- Check update interval configuration

**2. High Deviation Errors**:
- Review max_deviation_bps setting
- Check oracle source consistency
- Investigate potential manipulation

**3. Cache Misses**:
- Verify Redis connection
- Check cache TTL settings
- Monitor update frequency

**4. Database Performance**:
- Review query indices
- Check connection pool size
- Consider materialized view refresh

## Security Considerations

1. **Oracle Manipulation**: Multiple source validation prevents single-point manipulation
2. **Price Staleness**: Automatic rejection of stale data
3. **Confidence Intervals**: High uncertainty prices rejected
4. **Rate Limiting**: API endpoints should be rate limited
5. **Authentication**: Consider adding API keys for production
6. **Monitoring**: Real-time alerts for anomalies

## Future Enhancements

1. **Additional Oracle Sources**:
   - DIA Protocol
   - Chainlink (cross-chain)
   - Band Protocol
   - Custom CEX VWAP

2. **Advanced Analytics**:
   - Volatility indices
   - Correlation analysis
   - Liquidity metrics
   - Historical backtesting

3. **Performance**:
   - WebSocket connection to oracles
   - Price compression for storage
   - Horizontal scaling support
   - Edge caching (CDN)

4. **Reliability**:
   - Multi-region deployment
   - Automated failover
   - Circuit breaker patterns
   - Graceful degradation

## License

MIT License - See LICENSE file for details

## Support

For issues and questions:
- GitHub Issues: [repository-url]
- Documentation: [docs-url]
- Discord: [discord-url]
