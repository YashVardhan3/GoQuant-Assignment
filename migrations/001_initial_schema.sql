-- Migration: Create price history and oracle tables
-- Version: 001
-- Description: Initial schema for oracle price feed system

-- Price history table (stores all price updates)
CREATE TABLE IF NOT EXISTS price_history (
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
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT price_positive CHECK (price > 0)
);

-- Create index for faster queries
CREATE INDEX idx_price_history_symbol_timestamp ON price_history(symbol, timestamp DESC);
CREATE INDEX idx_price_history_timestamp ON price_history(timestamp DESC);
CREATE INDEX idx_price_history_symbol ON price_history(symbol);

-- Source prices table (individual oracle source prices)
CREATE TABLE IF NOT EXISTS source_prices (
    id BIGSERIAL PRIMARY KEY,
    symbol VARCHAR(32) NOT NULL,
    source VARCHAR(32) NOT NULL,
    price DOUBLE PRECISION NOT NULL,
    confidence DOUBLE PRECISION NOT NULL,
    weight DOUBLE PRECISION NOT NULL,
    timestamp TIMESTAMP NOT NULL,
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP,
    CONSTRAINT source_price_positive CHECK (price > 0)
);

-- Create index for faster queries
CREATE INDEX idx_source_prices_symbol_timestamp ON source_prices(symbol, timestamp DESC);
CREATE INDEX idx_source_prices_source ON source_prices(source);

-- Oracle health metrics table
CREATE TABLE IF NOT EXISTS oracle_health (
    id BIGSERIAL PRIMARY KEY,
    source VARCHAR(32) NOT NULL,
    symbol VARCHAR(32) NOT NULL,
    is_healthy BOOLEAN NOT NULL,
    last_update_secs_ago INTEGER,
    error_message TEXT,
    timestamp TIMESTAMP NOT NULL,
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- Create index for health queries
CREATE INDEX idx_oracle_health_source_timestamp ON oracle_health(source, timestamp DESC);
CREATE INDEX idx_oracle_health_symbol ON oracle_health(symbol);

-- Price deviation alerts table
CREATE TABLE IF NOT EXISTS price_deviation_alerts (
    id BIGSERIAL PRIMARY KEY,
    symbol VARCHAR(32) NOT NULL,
    source VARCHAR(32) NOT NULL,
    price DOUBLE PRECISION NOT NULL,
    median_price DOUBLE PRECISION NOT NULL,
    deviation_pct DOUBLE PRECISION NOT NULL,
    severity VARCHAR(16) NOT NULL,
    message TEXT,
    timestamp TIMESTAMP NOT NULL,
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- Create index for alerts
CREATE INDEX idx_price_deviation_alerts_timestamp ON price_deviation_alerts(timestamp DESC);
CREATE INDEX idx_price_deviation_alerts_symbol ON price_deviation_alerts(symbol);
CREATE INDEX idx_price_deviation_alerts_severity ON price_deviation_alerts(severity);

-- Source reliability statistics table
CREATE TABLE IF NOT EXISTS source_reliability (
    id BIGSERIAL PRIMARY KEY,
    source VARCHAR(32) NOT NULL UNIQUE,
    total_updates BIGINT NOT NULL DEFAULT 0,
    successful_updates BIGINT NOT NULL DEFAULT 0,
    failed_updates BIGINT NOT NULL DEFAULT 0,
    avg_latency_ms DOUBLE PRECISION,
    uptime_pct DOUBLE PRECISION,
    last_success_at TIMESTAMP,
    last_failure_at TIMESTAMP,
    updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- Create index for reliability queries
CREATE INDEX idx_source_reliability_source ON source_reliability(source);

-- Manipulation detection events table
CREATE TABLE IF NOT EXISTS manipulation_events (
    id BIGSERIAL PRIMARY KEY,
    symbol VARCHAR(32) NOT NULL,
    event_type VARCHAR(32) NOT NULL,
    description TEXT NOT NULL,
    severity VARCHAR(16) NOT NULL,
    source_prices JSONB,
    timestamp TIMESTAMP NOT NULL,
    created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP
);

-- Create index for manipulation events
CREATE INDEX idx_manipulation_events_timestamp ON manipulation_events(timestamp DESC);
CREATE INDEX idx_manipulation_events_symbol ON manipulation_events(symbol);
CREATE INDEX idx_manipulation_events_severity ON manipulation_events(severity);

-- Create view for latest prices
CREATE OR REPLACE VIEW latest_prices AS
SELECT DISTINCT ON (symbol)
    symbol,
    price,
    median_price,
    confidence_score,
    num_sources,
    timestamp
FROM price_history
ORDER BY symbol, timestamp DESC;

-- Create view for oracle health summary
CREATE OR REPLACE VIEW oracle_health_summary AS
SELECT 
    source,
    COUNT(*) as total_checks,
    SUM(CASE WHEN is_healthy THEN 1 ELSE 0 END) as healthy_checks,
    AVG(CASE WHEN is_healthy THEN 1.0 ELSE 0.0 END) * 100 as uptime_pct,
    MAX(timestamp) as last_check_at
FROM oracle_health
WHERE timestamp > NOW() - INTERVAL '24 hours'
GROUP BY source;

-- Create function to clean old data
CREATE OR REPLACE FUNCTION cleanup_old_data(retention_days INTEGER)
RETURNS TABLE(
    price_history_deleted BIGINT,
    source_prices_deleted BIGINT,
    oracle_health_deleted BIGINT,
    alerts_deleted BIGINT
) AS $$
DECLARE
    ph_deleted BIGINT;
    sp_deleted BIGINT;
    oh_deleted BIGINT;
    al_deleted BIGINT;
BEGIN
    -- Delete old price history
    DELETE FROM price_history 
    WHERE timestamp < NOW() - (retention_days || ' days')::INTERVAL;
    GET DIAGNOSTICS ph_deleted = ROW_COUNT;
    
    -- Delete old source prices
    DELETE FROM source_prices 
    WHERE timestamp < NOW() - (retention_days || ' days')::INTERVAL;
    GET DIAGNOSTICS sp_deleted = ROW_COUNT;
    
    -- Delete old oracle health records
    DELETE FROM oracle_health 
    WHERE timestamp < NOW() - (retention_days || ' days')::INTERVAL;
    GET DIAGNOSTICS oh_deleted = ROW_COUNT;
    
    -- Delete old alerts
    DELETE FROM price_deviation_alerts 
    WHERE timestamp < NOW() - (retention_days || ' days')::INTERVAL;
    GET DIAGNOSTICS al_deleted = ROW_COUNT;
    
    RETURN QUERY SELECT ph_deleted, sp_deleted, oh_deleted, al_deleted;
END;
$$ LANGUAGE plpgsql;

-- Create function to get price statistics
CREATE OR REPLACE FUNCTION get_price_stats(
    p_symbol VARCHAR(32),
    p_interval INTERVAL DEFAULT INTERVAL '1 hour'
)
RETURNS TABLE(
    symbol VARCHAR(32),
    avg_price DOUBLE PRECISION,
    min_price DOUBLE PRECISION,
    max_price DOUBLE PRECISION,
    std_dev DOUBLE PRECISION,
    num_updates BIGINT,
    avg_confidence DOUBLE PRECISION
) AS $$
BEGIN
    RETURN QUERY
    SELECT 
        ph.symbol,
        AVG(ph.price)::DOUBLE PRECISION as avg_price,
        MIN(ph.price)::DOUBLE PRECISION as min_price,
        MAX(ph.price)::DOUBLE PRECISION as max_price,
        STDDEV(ph.price)::DOUBLE PRECISION as std_dev,
        COUNT(*)::BIGINT as num_updates,
        AVG(ph.confidence_score)::DOUBLE PRECISION as avg_confidence
    FROM price_history ph
    WHERE ph.symbol = p_symbol
        AND ph.timestamp > NOW() - p_interval
    GROUP BY ph.symbol;
END;
$$ LANGUAGE plpgsql;

-- Insert initial source reliability records
INSERT INTO source_reliability (source, total_updates, successful_updates, failed_updates)
VALUES 
    ('Pyth', 0, 0, 0),
    ('Switchboard', 0, 0, 0)
ON CONFLICT (source) DO NOTHING;

-- Grant necessary permissions (adjust based on your user)
-- GRANT ALL PRIVILEGES ON ALL TABLES IN SCHEMA public TO oracle_service;
-- GRANT ALL PRIVILEGES ON ALL SEQUENCES IN SCHEMA public TO oracle_service;
