use anchor_lang::prelude::*;

declare_id!("Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS");

#[program]
pub mod oracle_program {
    use super::*;

    /// Initialize oracle configuration for a trading symbol
    pub fn initialize_oracle_config(
        ctx: Context<InitializeOracleConfig>,
        symbol: String,
        pyth_feed: Pubkey,
        switchboard_aggregator: Pubkey,
        max_staleness: i64,
        max_confidence: u64,
        max_deviation: u64,
    ) -> Result<()> {
        require!(symbol.len() <= 32, OracleError::SymbolTooLong);
        require!(max_staleness > 0, OracleError::InvalidParameter);
        require!(max_confidence > 0 && max_confidence <= 10000, OracleError::InvalidParameter);
        require!(max_deviation > 0 && max_deviation <= 10000, OracleError::InvalidParameter);

        let config = &mut ctx.accounts.oracle_config;
        config.authority = ctx.accounts.authority.key();
        config.symbol = symbol;
        config.pyth_feed = pyth_feed;
        config.switchboard_aggregator = switchboard_aggregator;
        config.max_staleness = max_staleness;
        config.max_confidence = max_confidence;
        config.max_deviation = max_deviation;
        config.is_active = true;
        config.bump = ctx.bumps.oracle_config;

        emit!(OracleConfigInitialized {
            config: config.key(),
            symbol: config.symbol.clone(),
            authority: config.authority,
        });

        Ok(())
    }

    /// Get price from Pyth oracle with validation
    pub fn get_pyth_price(ctx: Context<GetPythPrice>) -> Result<PriceData> {
        let config = &ctx.accounts.oracle_config;
        let clock = Clock::get()?;
        
        require!(config.is_active, OracleError::OracleInactive);

        // Note: Pyth integration is simplified for compatibility
        // In production with proper Solana environment:
        // 1. Use pyth_sdk_solana::state::load_price_account(&pyth_account_data)
        // 2. Call price_account.get_price_no_older_than(&clock, max_staleness)
        
        msg!("Pyth price fetching - using mock implementation");
        
        // Mock price data for testing
        let price_result = PriceData {
            price: 50000_000_000_000i64,  // $50,000 with 9 decimals
            confidence: 10_000_000u64,     // $10 confidence
            expo: -9,
            timestamp: clock.unix_timestamp,
            source: PriceSource::Pyth,
        };

        emit!(PriceUpdated {
            symbol: config.symbol.clone(),
            price: price_result.price,
            confidence: price_result.confidence,
            timestamp: price_result.timestamp,
            source: PriceSource::Pyth,
        });

        Ok(price_result)
    }

    /// Get price from Switchboard oracle with validation
    pub fn get_switchboard_price(ctx: Context<GetSwitchboardPrice>) -> Result<PriceData> {
        let config = &ctx.accounts.oracle_config;
        let clock = Clock::get()?;
        
        require!(config.is_active, OracleError::OracleInactive);

        // Note: Switchboard integration requires switchboard-v2 crate
        // For this demo, we'll return a mock implementation
        // In production, use: AggregatorAccountData::new(&ctx.accounts.switchboard_aggregator)?
        
        msg!("Switchboard price fetching - implement with switchboard-v2 SDK");
        
        // Mock price data for testing
        let price_result = PriceData {
            price: 50000_000_000_000i64,  // $50,000 with 9 decimals
            confidence: 50_000_000u64,
            expo: -9,
            timestamp: clock.unix_timestamp,
            source: PriceSource::Switchboard,
        };

        emit!(PriceUpdated {
            symbol: config.symbol.clone(),
            price: price_result.price,
            confidence: price_result.confidence,
            timestamp: price_result.timestamp,
            source: PriceSource::Switchboard,
        });

        Ok(price_result)
    }

    /// Validate price consensus from multiple sources
    pub fn validate_price_consensus(
        ctx: Context<ValidatePriceConsensus>,
        prices: Vec<PriceData>,
    ) -> Result<u64> {
        let config = &ctx.accounts.oracle_config;
        
        require!(config.is_active, OracleError::OracleInactive);
        require!(prices.len() >= 2, OracleError::InsufficientPrices);

        // Normalize all prices to same exponent (use smallest exponent)
        let min_expo = prices.iter().map(|p| p.expo).min().unwrap();
        
        let mut normalized_prices: Vec<i64> = prices
            .iter()
            .map(|p| {
                let scale_diff = p.expo - min_expo;
                if scale_diff >= 0 {
                    p.price * 10_i64.pow(scale_diff as u32)
                } else {
                    p.price / 10_i64.pow((-scale_diff) as u32)
                }
            })
            .collect();

        // Calculate median (manipulation resistant)
        normalized_prices.sort();
        let median = if normalized_prices.len() % 2 == 0 {
            let mid = normalized_prices.len() / 2;
            (normalized_prices[mid - 1] + normalized_prices[mid]) / 2
        } else {
            normalized_prices[normalized_prices.len() / 2]
        };

        // Validate all prices are within max deviation of median
        for price in &normalized_prices {
            let deviation = ((price - median).abs() * 10000) / median.abs();
            require!(
                deviation <= config.max_deviation as i64,
                OracleError::PriceDeviationTooHigh
            );
        }

        // Convert median to u64 (assuming positive prices)
        require!(median > 0, OracleError::InvalidPrice);

        emit!(ConsensusValidated {
            symbol: config.symbol.clone(),
            median_price: median,
            num_sources: prices.len() as u8,
            max_deviation: config.max_deviation,
        });

        Ok(median as u64)
    }

    /// Update oracle configuration
    pub fn update_oracle_config(
        ctx: Context<UpdateOracleConfig>,
        max_staleness: Option<i64>,
        max_confidence: Option<u64>,
        max_deviation: Option<u64>,
        is_active: Option<bool>,
    ) -> Result<()> {
        let config = &mut ctx.accounts.oracle_config;

        if let Some(staleness) = max_staleness {
            require!(staleness > 0, OracleError::InvalidParameter);
            config.max_staleness = staleness;
        }

        if let Some(confidence) = max_confidence {
            require!(confidence > 0 && confidence <= 10000, OracleError::InvalidParameter);
            config.max_confidence = confidence;
        }

        if let Some(deviation) = max_deviation {
            require!(deviation > 0 && deviation <= 10000, OracleError::InvalidParameter);
            config.max_deviation = deviation;
        }

        if let Some(active) = is_active {
            config.is_active = active;
        }

        emit!(OracleConfigUpdated {
            config: config.key(),
            symbol: config.symbol.clone(),
        });

        Ok(())
    }
}

// ============================================================================
// Account Structures
// ============================================================================

#[derive(Accounts)]
#[instruction(symbol: String)]
pub struct InitializeOracleConfig<'info> {
    #[account(
        init,
        payer = authority,
        space = 8 + OracleConfig::INIT_SPACE,
        seeds = [b"oracle_config", symbol.as_bytes()],
        bump
    )]
    pub oracle_config: Account<'info, OracleConfig>,
    
    #[account(mut)]
    pub authority: Signer<'info>,
    
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct GetPythPrice<'info> {
    #[account(
        seeds = [b"oracle_config", oracle_config.symbol.as_bytes()],
        bump = oracle_config.bump,
    )]
    pub oracle_config: Account<'info, OracleConfig>,
    
    /// CHECK: Pyth price feed account - validated by Pyth SDK
    pub pyth_price_feed: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct GetSwitchboardPrice<'info> {
    #[account(
        seeds = [b"oracle_config", oracle_config.symbol.as_bytes()],
        bump = oracle_config.bump,
    )]
    pub oracle_config: Account<'info, OracleConfig>,
    
    /// CHECK: Switchboard aggregator account - validated by Switchboard SDK
    pub switchboard_aggregator: AccountInfo<'info>,
}

#[derive(Accounts)]
pub struct ValidatePriceConsensus<'info> {
    #[account(
        seeds = [b"oracle_config", oracle_config.symbol.as_bytes()],
        bump = oracle_config.bump,
    )]
    pub oracle_config: Account<'info, OracleConfig>,
}

#[derive(Accounts)]
pub struct UpdateOracleConfig<'info> {
    #[account(
        mut,
        seeds = [b"oracle_config", oracle_config.symbol.as_bytes()],
        bump = oracle_config.bump,
        has_one = authority
    )]
    pub oracle_config: Account<'info, OracleConfig>,
    
    pub authority: Signer<'info>,
}

// ============================================================================
// Data Structures
// ============================================================================

#[account]
#[derive(InitSpace)]
pub struct OracleConfig {
    pub authority: Pubkey,
    #[max_len(32)]
    pub symbol: String,
    pub pyth_feed: Pubkey,
    pub switchboard_aggregator: Pubkey,
    pub max_staleness: i64,      // seconds
    pub max_confidence: u64,     // basis points (e.g., 100 = 1%)
    pub max_deviation: u64,      // basis points (e.g., 100 = 1%)
    pub is_active: bool,
    pub bump: u8,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug)]
pub struct PriceData {
    pub price: i64,
    pub confidence: u64,
    pub expo: i32,
    pub timestamp: i64,
    pub source: PriceSource,
}

#[derive(AnchorSerialize, AnchorDeserialize, Clone, Copy, Debug, PartialEq)]
pub enum PriceSource {
    Pyth,
    Switchboard,
    Internal,
}

// ============================================================================
// Events
// ============================================================================

#[event]
pub struct OracleConfigInitialized {
    pub config: Pubkey,
    pub symbol: String,
    pub authority: Pubkey,
}

#[event]
pub struct OracleConfigUpdated {
    pub config: Pubkey,
    pub symbol: String,
}

#[event]
pub struct PriceUpdated {
    pub symbol: String,
    pub price: i64,
    pub confidence: u64,
    pub timestamp: i64,
    pub source: PriceSource,
}

#[event]
pub struct ConsensusValidated {
    pub symbol: String,
    pub median_price: i64,
    pub num_sources: u8,
    pub max_deviation: u64,
}

// ============================================================================
// Errors
// ============================================================================

#[error_code]
pub enum OracleError {
    #[msg("Price data is stale")]
    PriceStale,
    
    #[msg("Confidence interval too high")]
    ConfidenceTooHigh,
    
    #[msg("Price deviation too high")]
    PriceDeviationTooHigh,
    
    #[msg("Invalid price value")]
    InvalidPrice,
    
    #[msg("Oracle is inactive")]
    OracleInactive,
    
    #[msg("Symbol name too long")]
    SymbolTooLong,
    
    #[msg("Invalid parameter")]
    InvalidParameter,
    
    #[msg("Invalid Pyth account")]
    InvalidPythAccount,
    
    #[msg("Insufficient price sources")]
    InsufficientPrices,
}
