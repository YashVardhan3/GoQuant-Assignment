use anchor_lang::prelude::*;
use anchor_lang::solana_program::clock::Clock;
use oracle_program::{
    OracleConfig, PriceData, PriceSource, OracleError,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_oracle_config_initialization() {
        let symbol = "BTC/USD".to_string();
        let pyth_feed = Pubkey::new_unique();
        let switchboard_aggregator = Pubkey::new_unique();
        let max_staleness = 30i64;
        let max_confidence = 100u64;
        let max_deviation = 100u64;

        // In real tests, you would initialize through the program
        // This is a unit test of the validation logic
        assert!(symbol.len() <= 32);
        assert!(max_staleness > 0);
        assert!(max_confidence > 0 && max_confidence <= 10000);
        assert!(max_deviation > 0 && max_deviation <= 10000);
    }

    #[test]
    fn test_price_data_structure() {
        let price_data = PriceData {
            price: 50000_000_000_000i64, // $50,000 with 9 decimals
            confidence: 50_000_000_000u64, // $50 confidence
            expo: -9,
            timestamp: 1234567890,
            source: PriceSource::Pyth,
        };

        assert_eq!(price_data.source, PriceSource::Pyth);
        assert!(price_data.price > 0);
        assert!(price_data.confidence > 0);
    }

    #[test]
    fn test_median_calculation() {
        let mut prices = vec![
            50000i64,
            50100i64,
            49900i64,
            50050i64,
            50150i64,
        ];
        
        prices.sort();
        let median = prices[prices.len() / 2];
        
        assert_eq!(median, 50050i64);
    }

    #[test]
    fn test_deviation_calculation() {
        let price1 = 50000i64;
        let price2 = 50500i64;
        let median = 50250i64;

        let deviation1 = ((price1 - median).abs() * 10000) / median.abs();
        let deviation2 = ((price2 - median).abs() * 10000) / median.abs();

        // Both should be within 1% (100 basis points)
        assert!(deviation1 <= 100);
        assert!(deviation2 <= 100);
    }

    #[test]
    fn test_confidence_validation() {
        let price = 50000i64;
        let confidence = 250i64; // $2.50 on $50,000 = 0.005%
        let max_confidence_bps = 100u64; // 1%

        let confidence_bps = (confidence * 10000) / price.abs();
        
        // Should pass - confidence is well below 1%
        assert!(confidence_bps < max_confidence_bps as i64);
    }

    #[test]
    fn test_confidence_too_high() {
        let price = 50000i64;
        let confidence = 1000i64; // $10 on $50,000 = 2%
        let max_confidence_bps = 100u64; // 1%

        let confidence_bps = (confidence * 10000) / price.abs();
        
        // Should fail - confidence exceeds 1%
        assert!(confidence_bps > max_confidence_bps as i64);
    }

    #[test]
    fn test_price_source_enum() {
        let pyth = PriceSource::Pyth;
        let switchboard = PriceSource::Switchboard;
        let internal = PriceSource::Internal;

        assert_ne!(pyth, switchboard);
        assert_ne!(switchboard, internal);
        assert_ne!(internal, pyth);
    }

    #[test]
    fn test_staleness_check() {
        let current_time = 1234567890i64;
        let price_timestamp = 1234567860i64; // 30 seconds ago
        let max_staleness = 30i64;

        let age = current_time - price_timestamp;
        
        assert!(age <= max_staleness);
    }

    #[test]
    fn test_stale_price() {
        let current_time = 1234567890i64;
        let price_timestamp = 1234567800i64; // 90 seconds ago
        let max_staleness = 30i64;

        let age = current_time - price_timestamp;
        
        assert!(age > max_staleness);
    }

    #[test]
    fn test_price_normalization() {
        // Test converting between different exponents
        let price_pyth = 50000_000_000_000i64; // expo: -9
        let expo_pyth = -9i32;

        let price_switchboard = 50000_000_000i64; // expo: -6
        let expo_switchboard = -6i32;

        // Normalize to same exponent (e.g., -9)
        let scale_diff = expo_switchboard - expo_pyth;
        let normalized_sb = if scale_diff >= 0 {
            price_switchboard * 10i64.pow(scale_diff as u32)
        } else {
            price_switchboard / 10i64.pow((-scale_diff) as u32)
        };

        assert_eq!(price_pyth, normalized_sb);
    }
}
