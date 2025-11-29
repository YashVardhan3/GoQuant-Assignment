-- Migration: Add partitioning for price_history table
-- Version: 002
-- Description: Partition price_history by month for better performance

-- Create partitioned table (if needed in future for very large datasets)
-- This migration prepares for horizontal scaling

-- Add indices for common query patterns
CREATE INDEX IF NOT EXISTS idx_price_history_symbol_created_at 
ON price_history(symbol, created_at DESC);

-- Add composite index for aggregation queries
CREATE INDEX IF NOT EXISTS idx_price_history_timestamp_symbol_price 
ON price_history(timestamp DESC, symbol, price);

-- Add index for confidence score filtering
CREATE INDEX IF NOT EXISTS idx_price_history_confidence 
ON price_history(confidence_score) 
WHERE confidence_score < 0.9;

-- Create materialized view for price analytics
CREATE MATERIALIZED VIEW IF NOT EXISTS price_analytics_hourly AS
SELECT 
    symbol,
    DATE_TRUNC('hour', timestamp) as hour,
    AVG(price) as avg_price,
    MIN(price) as min_price,
    MAX(price) as max_price,
    STDDEV(price) as std_dev,
    AVG(confidence_score) as avg_confidence,
    COUNT(*) as num_updates,
    AVG(num_sources) as avg_sources
FROM price_history
GROUP BY symbol, DATE_TRUNC('hour', timestamp);

-- Create index on materialized view
CREATE INDEX idx_price_analytics_hourly_symbol_hour 
ON price_analytics_hourly(symbol, hour DESC);

-- Create refresh function for materialized view
CREATE OR REPLACE FUNCTION refresh_price_analytics()
RETURNS void AS $$
BEGIN
    REFRESH MATERIALIZED VIEW CONCURRENTLY price_analytics_hourly;
END;
$$ LANGUAGE plpgsql;

-- Add trigger to track price changes
CREATE OR REPLACE FUNCTION notify_large_price_change()
RETURNS TRIGGER AS $$
DECLARE
    prev_price DOUBLE PRECISION;
    price_change_pct DOUBLE PRECISION;
BEGIN
    -- Get previous price for this symbol
    SELECT price INTO prev_price
    FROM price_history
    WHERE symbol = NEW.symbol
        AND timestamp < NEW.timestamp
    ORDER BY timestamp DESC
    LIMIT 1;
    
    -- Calculate percentage change
    IF prev_price IS NOT NULL AND prev_price > 0 THEN
        price_change_pct := ABS((NEW.price - prev_price) / prev_price) * 100;
        
        -- If price changed by more than 5%, log it
        IF price_change_pct > 5.0 THEN
            INSERT INTO price_deviation_alerts (
                symbol, source, price, median_price, 
                deviation_pct, severity, message, timestamp
            )
            VALUES (
                NEW.symbol, 'system', NEW.price, prev_price,
                price_change_pct, 'high',
                format('Large price change detected: %.2f%%', price_change_pct),
                NEW.timestamp
            );
        END IF;
    END IF;
    
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

-- Create trigger
DROP TRIGGER IF EXISTS large_price_change_trigger ON price_history;
CREATE TRIGGER large_price_change_trigger
    AFTER INSERT ON price_history
    FOR EACH ROW
    EXECUTE FUNCTION notify_large_price_change();

-- Create function to get source performance metrics
CREATE OR REPLACE FUNCTION get_source_performance(
    time_window INTERVAL DEFAULT INTERVAL '24 hours'
)
RETURNS TABLE(
    source VARCHAR,
    total_prices BIGINT,
    avg_price DOUBLE PRECISION,
    avg_confidence DOUBLE PRECISION,
    uptime_pct DOUBLE PRECISION
) AS $$
BEGIN
    RETURN QUERY
    SELECT 
        sp.source::VARCHAR,
        COUNT(*)::BIGINT as total_prices,
        AVG(sp.price)::DOUBLE PRECISION as avg_price,
        AVG(sp.confidence)::DOUBLE PRECISION as avg_confidence,
        (COUNT(*) * 100.0 / NULLIF(
            (SELECT COUNT(*) FROM price_history 
             WHERE timestamp > NOW() - time_window), 0
        ))::DOUBLE PRECISION as uptime_pct
    FROM source_prices sp
    WHERE sp.timestamp > NOW() - time_window
    GROUP BY sp.source
    ORDER BY uptime_pct DESC;
END;
$$ LANGUAGE plpgsql;
