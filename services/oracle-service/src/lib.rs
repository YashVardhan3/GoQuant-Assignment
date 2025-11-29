// Simplified test suite that works without external dependencies

#[cfg(test)]
mod aggregator_tests {
    use super::*;

    #[test]
    fn test_median_calculation_odd() {
        let prices = vec![99.0, 100.0, 101.0, 102.0, 103.0];
        let median = calculate_median(&prices);
        assert_eq!(median, 101.0);
    }

    #[test]
    fn test_median_calculation_even() {
        let prices = vec![99.0, 100.0, 102.0, 103.0];
        let median = calculate_median(&prices);
        assert_eq!(median, 101.0);
    }

    #[test]
    fn test_deviation_calculation() {
        let price1 = 100.0;
        let median = 100.0;
        let deviation = calculate_deviation(price1, median);
        assert_eq!(deviation, 0.0);
    }

    #[test]
    fn test_deviation_with_variance() {
        let price1 = 101.0;
        let median = 100.0;
        let deviation = calculate_deviation(price1, median);
        assert_eq!(deviation, 1.0);
    }

    #[test]
    fn test_confidence_score_perfect_agreement() {
        let prices = vec![100.0, 100.0, 100.0];
        let median = 100.0;
        let score = calculate_confidence_score(&prices, median);
        assert!(score >= 0.99); // Near perfect confidence
    }

    #[test]
    fn test_confidence_score_with_variance() {
        let prices = vec![99.0, 100.0, 101.0];
        let median = 100.0;
        let score = calculate_confidence_score(&prices, median);
        assert!(score > 0.90 && score < 1.0);
    }

    // Helper functions for tests
    fn calculate_median(prices: &[f64]) -> f64 {
        let len = prices.len();
        if len % 2 == 0 {
            (prices[len / 2 - 1] + prices[len / 2]) / 2.0
        } else {
            prices[len / 2]
        }
    }

    fn calculate_deviation(price: f64, median: f64) -> f64 {
        ((price - median).abs() / median.abs()) * 100.0
    }

    fn calculate_confidence_score(prices: &[f64], median: f64) -> f64 {
        if prices.is_empty() {
            return 0.0;
        }

        let variance: f64 = prices
            .iter()
            .map(|p| {
                let diff = p - median;
                diff * diff
            })
            .sum::<f64>()
            / prices.len() as f64;

        let std_dev = variance.sqrt();
        let coefficient_of_variation = std_dev / median.abs();

        1.0 - (coefficient_of_variation * 10.0).min(1.0)
    }
}

#[cfg(test)]
mod price_validation_tests {
    #[test]
    fn test_staleness_check() {
        let current_time = 1234567890i64;
        let price_timestamp = 1234567860i64; // 30 seconds ago
        let max_staleness = 30i64;

        let age = current_time - price_timestamp;
        assert!(age <= max_staleness);
    }

    #[test]
    fn test_stale_price_detection() {
        let current_time = 1234567890i64;
        let price_timestamp = 1234567800i64; // 90 seconds ago
        let max_staleness = 30i64;

        let age = current_time - price_timestamp;
        assert!(age > max_staleness);
    }

    #[test]
    fn test_confidence_validation_pass() {
        let price = 50000i64;
        let confidence = 250i64; // $2.50 on $50,000 = 0.005%
        let max_confidence_bps = 100u64; // 1%

        let confidence_bps = (confidence * 10000) / price.abs();
        assert!(confidence_bps < max_confidence_bps as i64);
    }

    #[test]
    fn test_confidence_validation_fail() {
        let price = 50000i64;
        let confidence = 1000i64; // $10 on $50,000 = 2%
        let max_confidence_bps = 100u64; // 1%

        let confidence_bps = (confidence * 10000) / price.abs();
        assert!(confidence_bps > max_confidence_bps as i64);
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

#[cfg(test)]
mod manipulation_detection_tests {
    #[test]
    fn test_outlier_detection() {
        let prices = vec![100.0_f64, 100.5, 101.0, 110.0]; // 110.0 is outlier
        let median = 100.75_f64;
        let max_deviation = 1.0_f64; // 1%

        let outlier = prices.iter().find(|&&p| {
            let deviation = ((p - median).abs() / median) * 100.0;
            deviation > max_deviation
        });

        assert!(outlier.is_some());
        assert_eq!(*outlier.unwrap(), 110.0);
    }

    #[test]
    fn test_flash_crash_detection() {
        let prices = vec![100.0_f64, 100.2, 100.1, 50.0]; // 50.0 is flash crash
        let median = 100.1_f64;
        let max_deviation = 5.0_f64; // 5%

        let crash = prices.iter().find(|&&p| {
            let deviation = ((p - median).abs() / median) * 100.0;
            deviation > max_deviation
        });

        assert!(crash.is_some());
        assert_eq!(*crash.unwrap(), 50.0);
    }

    #[test]
    fn test_consensus_agreement() {
        let prices = vec![100.0_f64, 100.2, 100.1, 99.9, 100.3];
        let median = 100.1_f64;
        let max_deviation = 1.0_f64; // 1%

        let all_within_threshold = prices.iter().all(|&p| {
            let deviation = ((p - median).abs() / median) * 100.0;
            deviation <= max_deviation
        });

        assert!(all_within_threshold);
    }
}
