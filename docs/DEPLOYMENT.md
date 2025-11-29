# Oracle Integration & Price Feed System - Deployment Guide

## Table of Contents

1. [Prerequisites](#prerequisites)
2. [Local Development Setup](#local-development-setup)
3. [Smart Contract Deployment](#smart-contract-deployment)
4. [Backend Service Deployment](#backend-service-deployment)
5. [Docker Deployment](#docker-deployment)
6. [Production Deployment](#production-deployment)
7. [Monitoring & Maintenance](#monitoring--maintenance)
8. [Troubleshooting](#troubleshooting)

---

## Prerequisites

### System Requirements

- **OS**: Linux (Ubuntu 22.04+), macOS, or Windows with WSL2
- **RAM**: Minimum 4GB, Recommended 8GB+
- **Disk**: 20GB+ free space
- **CPU**: 2+ cores

### Software Dependencies

#### 1. Rust (1.75+)

```bash
# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Verify installation
rustc --version
cargo --version
```

#### 2. Solana CLI (1.17+)

```bash
# Install Solana
sh -c "$(curl -sSfL https://release.solana.com/v1.17.0/install)"

# Add to PATH
export PATH="$HOME/.local/share/solana/install/active_release/bin:$PATH"

# Verify installation
solana --version
```

#### 3. Anchor Framework (0.29+)

```bash
# Install AVM (Anchor Version Manager)
cargo install --git https://github.com/coral-xyz/anchor avm --locked --force

# Install Anchor 0.29.0
avm install 0.29.0
avm use 0.29.0

# Verify installation
anchor --version
```

#### 4. Node.js (18+)

```bash
# Using nvm
curl -o- https://raw.githubusercontent.com/nvm-sh/nvm/v0.39.0/install.sh | bash
nvm install 18
nvm use 18

# Verify installation
node --version
npm --version
```

#### 5. PostgreSQL (15+)

```bash
# Ubuntu/Debian
sudo apt update
sudo apt install postgresql postgresql-contrib

# macOS
brew install postgresql@15

# Start PostgreSQL
sudo systemctl start postgresql  # Linux
brew services start postgresql@15  # macOS

# Create database
sudo -u postgres createdb oracle_db

# Create user (optional)
sudo -u postgres psql -c "CREATE USER oracle_user WITH PASSWORD 'your_password';"
sudo -u postgres psql -c "GRANT ALL PRIVILEGES ON DATABASE oracle_db TO oracle_user;"
```

#### 6. Redis (7+)

```bash
# Ubuntu/Debian
sudo apt install redis-server

# macOS
brew install redis

# Start Redis
sudo systemctl start redis  # Linux
brew services start redis  # macOS

# Verify installation
redis-cli ping  # Should return "PONG"
```

---

## Local Development Setup

### 1. Clone Repository

```bash
git clone <repository-url>
cd GoQuant\ Assignment
```

### 2. Configure Environment

```bash
# Copy environment template
cp .env.example .env

# Edit configuration
nano .env
```

**Edit `.env`**:
```bash
# Solana Configuration
SOLANA_RPC_URL=https://api.devnet.solana.com
SOLANA_WS_URL=wss://api.devnet.solana.com

# Database Configuration
DATABASE_URL=postgresql://postgres:password@localhost:5432/oracle_db
DATABASE_POOL_SIZE=10

# Redis Configuration
REDIS_URL=redis://localhost:6379
REDIS_POOL_SIZE=10

# Service Configuration
SERVICE_HOST=0.0.0.0
SERVICE_PORT=8080
PRICE_UPDATE_INTERVAL_MS=500
MAX_PRICE_STALENESS_SECS=30

# Oracle Configuration
MAX_CONFIDENCE_BPS=100
MAX_DEVIATION_BPS=100
MIN_ORACLE_SOURCES=2
```

### 3. Run Database Migrations

```bash
# Run migrations
psql -d oracle_db -f migrations/001_initial_schema.sql
psql -d oracle_db -f migrations/002_performance_enhancements.sql

# Verify tables created
psql -d oracle_db -c "\dt"
```

### 4. Build and Run

```bash
# Build smart contract
cd programs/oracle-program
anchor build

# Build backend service
cd ../../services/oracle-service
cargo build

# Run service
cargo run
```

The service will start on `http://localhost:8080`.

---

## Smart Contract Deployment

### 1. Configure Solana CLI

```bash
# Set cluster (devnet for testing)
solana config set --url devnet

# Create or configure keypair
solana-keygen new --outfile ~/.config/solana/id.json

# Get some SOL (devnet)
solana airdrop 2

# Check balance
solana balance
```

### 2. Build Program

```bash
cd programs/oracle-program

# Build
anchor build

# Get program ID
solana address -k target/deploy/oracle_program-keypair.json
```

### 3. Update Program ID

Edit `Anchor.toml` and `programs/oracle-program/src/lib.rs` with your program ID:

```toml
[programs.devnet]
oracle_program = "YOUR_PROGRAM_ID_HERE"
```

```rust
declare_id!("YOUR_PROGRAM_ID_HERE");
```

### 4. Rebuild and Deploy

```bash
# Rebuild with new program ID
anchor build

# Deploy to devnet
anchor deploy --provider.cluster devnet

# Verify deployment
solana program show YOUR_PROGRAM_ID
```

### 5. Initialize Oracle Configurations

Create a script to initialize oracle configs for your trading symbols:

```bash
# Create TypeScript initialization script
cat > scripts/init-oracles.ts << 'EOF'
import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import { OracleProgram } from "../target/types/oracle_program";

async function main() {
  const provider = anchor.AnchorProvider.env();
  anchor.setProvider(provider);

  const program = anchor.workspace.OracleProgram as Program<OracleProgram>;

  // BTC/USD Configuration
  await program.methods
    .initializeOracleConfig(
      "BTC_USD",
      new anchor.web3.PublicKey("GVXRSBjFk6e6J3NbVPXohDJetcTjaeeuykUpbQF8UoMU"), // Pyth BTC/USD
      new anchor.web3.PublicKey("SWITCHBOARD_AGGREGATOR_ID"),
      30,   // max_staleness
      100,  // max_confidence (1%)
      100   // max_deviation (1%)
    )
    .rpc();

  console.log("Oracle configs initialized successfully");
}

main();
EOF

# Run initialization
npx ts-node scripts/init-oracles.ts
```

---

## Backend Service Deployment

### 1. Production Build

```bash
cd services/oracle-service

# Build release binary
cargo build --release

# Binary location
ls target/release/oracle-service
```

### 2. Configuration for Production

Create production config file:

```bash
cp .env.example .env.production
```

Edit `.env.production`:
```bash
SOLANA_RPC_URL=https://api.mainnet-beta.solana.com
SOLANA_WS_URL=wss://api.mainnet-beta.solana.com
DATABASE_URL=postgresql://oracle_user:secure_password@db-host:5432/oracle_db
REDIS_URL=redis://redis-host:6379
SERVICE_HOST=0.0.0.0
SERVICE_PORT=8080
```

### 3. Run Service

```bash
# Using environment file
./target/release/oracle-service

# Or with systemd (see below)
```

### 4. Systemd Service (Linux)

Create systemd service file:

```bash
sudo nano /etc/systemd/system/oracle-service.service
```

```ini
[Unit]
Description=Oracle Integration & Price Feed Service
After=network.target postgresql.service redis.service

[Service]
Type=simple
User=oracle
Group=oracle
WorkingDirectory=/opt/oracle-service
EnvironmentFile=/opt/oracle-service/.env.production
ExecStart=/opt/oracle-service/oracle-service
Restart=always
RestartSec=10

[Install]
WantedBy=multi-user.target
```

Enable and start:

```bash
sudo systemctl daemon-reload
sudo systemctl enable oracle-service
sudo systemctl start oracle-service
sudo systemctl status oracle-service
```

View logs:
```bash
sudo journalctl -u oracle-service -f
```

---

## Docker Deployment

### 1. Create Dockerfile

```dockerfile
# Build stage
FROM rust:1.75 as builder

WORKDIR /app
COPY . .

# Build release binary
RUN cd services/oracle-service && cargo build --release

# Runtime stage
FROM debian:bookworm-slim

# Install dependencies
RUN apt-get update && \
    apt-get install -y libssl3 ca-certificates && \
    rm -rf /var/lib/apt/lists/*

# Create user
RUN useradd -m -u 1000 oracle

# Copy binary
COPY --from=builder /app/services/oracle-service/target/release/oracle-service /usr/local/bin/

# Set ownership
RUN chown oracle:oracle /usr/local/bin/oracle-service

USER oracle
WORKDIR /home/oracle

EXPOSE 8080

CMD ["oracle-service"]
```

### 2. Docker Compose

```yaml
version: '3.8'

services:
  postgres:
    image: postgres:15-alpine
    environment:
      POSTGRES_DB: oracle_db
      POSTGRES_USER: oracle_user
      POSTGRES_PASSWORD: secure_password
    volumes:
      - postgres_data:/var/lib/postgresql/data
      - ./migrations:/docker-entrypoint-initdb.d
    ports:
      - "5432:5432"
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U oracle_user"]
      interval: 10s
      timeout: 5s
      retries: 5

  redis:
    image: redis:7-alpine
    ports:
      - "6379:6379"
    volumes:
      - redis_data:/data
    healthcheck:
      test: ["CMD", "redis-cli", "ping"]
      interval: 10s
      timeout: 5s
      retries: 5

  oracle-service:
    build: .
    depends_on:
      postgres:
        condition: service_healthy
      redis:
        condition: service_healthy
    environment:
      SOLANA_RPC_URL: https://api.mainnet-beta.solana.com
      SOLANA_WS_URL: wss://api.mainnet-beta.solana.com
      DATABASE_URL: postgresql://oracle_user:secure_password@postgres:5432/oracle_db
      REDIS_URL: redis://redis:6379
      SERVICE_HOST: 0.0.0.0
      SERVICE_PORT: 8080
      RUST_LOG: info
    ports:
      - "8080:8080"
    restart: unless-stopped

volumes:
  postgres_data:
  redis_data:
```

### 3. Build and Run

```bash
# Build images
docker-compose build

# Start services
docker-compose up -d

# View logs
docker-compose logs -f oracle-service

# Stop services
docker-compose down
```

---

## Production Deployment

### 1. Cloud Infrastructure (AWS Example)

#### RDS PostgreSQL

```bash
# Create RDS PostgreSQL instance
aws rds create-db-instance \
  --db-instance-identifier oracle-db \
  --db-instance-class db.t3.medium \
  --engine postgres \
  --engine-version 15.3 \
  --master-username admin \
  --master-user-password YOUR_PASSWORD \
  --allocated-storage 100 \
  --vpc-security-group-ids sg-xxxxx \
  --publicly-accessible
```

#### ElastiCache Redis

```bash
# Create ElastiCache Redis cluster
aws elasticache create-cache-cluster \
  --cache-cluster-id oracle-redis \
  --cache-node-type cache.t3.medium \
  --engine redis \
  --num-cache-nodes 1 \
  --security-group-ids sg-xxxxx
```

#### EC2 Instance

```bash
# Launch EC2 instance
aws ec2 run-instances \
  --image-id ami-xxxxx \
  --instance-type t3.medium \
  --key-name your-key \
  --security-group-ids sg-xxxxx \
  --user-data file://user-data.sh
```

### 2. Load Balancer Setup

```bash
# Create Application Load Balancer
aws elbv2 create-load-balancer \
  --name oracle-alb \
  --subnets subnet-xxxxx subnet-yyyyy \
  --security-groups sg-xxxxx

# Create target group
aws elbv2 create-target-group \
  --name oracle-targets \
  --protocol HTTP \
  --port 8080 \
  --vpc-id vpc-xxxxx \
  --health-check-path /health
```

### 3. Auto Scaling

```bash
# Create launch template
aws ec2 create-launch-template \
  --launch-template-name oracle-service-template \
  --version-description "Oracle Service v1" \
  --launch-template-data file://launch-template.json

# Create auto scaling group
aws autoscaling create-auto-scaling-group \
  --auto-scaling-group-name oracle-asg \
  --launch-template LaunchTemplateName=oracle-service-template \
  --min-size 2 \
  --max-size 10 \
  --desired-capacity 2 \
  --target-group-arns arn:aws:elasticloadbalancing:...
```

---

## Monitoring & Maintenance

### 1. Health Monitoring

```bash
# Check service health
curl http://localhost:8080/health

# Check system stats
curl http://localhost:8080/oracle/stats
```

### 2. Database Maintenance

```bash
# Vacuum database
psql -d oracle_db -c "VACUUM ANALYZE;"

# Check database size
psql -d oracle_db -c "SELECT pg_size_pretty(pg_database_size('oracle_db'));"

# Clean old data (retention: 90 days)
psql -d oracle_db -c "SELECT * FROM cleanup_old_data(90);"
```

### 3. Log Management

```bash
# View service logs
journalctl -u oracle-service -f

# Filter by error
journalctl -u oracle-service | grep ERROR

# Export logs
journalctl -u oracle-service --since "1 hour ago" > oracle-service.log
```

### 4. Backup Strategy

```bash
# PostgreSQL backup
pg_dump -h localhost -U oracle_user oracle_db > backup_$(date +%Y%m%d).sql

# Automated daily backup (cron)
0 2 * * * pg_dump -h localhost -U oracle_user oracle_db | gzip > /backups/oracle_db_$(date +\%Y\%m\%d).sql.gz
```

---

## Troubleshooting

### Common Issues

#### Service Won't Start

```bash
# Check logs
journalctl -u oracle-service -n 100

# Check dependencies
systemctl status postgresql
systemctl status redis

# Verify configuration
cat .env

# Test database connection
psql -d oracle_db -c "SELECT 1;"

# Test Redis connection
redis-cli ping
```

#### High Memory Usage

```bash
# Check memory
free -h

# Check service memory
ps aux | grep oracle-service

# Adjust database pool size in .env
DATABASE_POOL_SIZE=5
```

#### Price Staleness Errors

```bash
# Check RPC connectivity
curl -X POST https://api.mainnet-beta.solana.com \
  -H "Content-Type: application/json" \
  -d '{"jsonrpc":"2.0","id":1,"method":"getHealth"}'

# Check oracle update interval
grep PRICE_UPDATE_INTERVAL_MS .env

# View recent price updates
psql -d oracle_db -c "SELECT symbol, timestamp FROM price_history ORDER BY timestamp DESC LIMIT 10;"
```

#### Database Performance Issues

```bash
# Check slow queries
psql -d oracle_db -c "SELECT query, calls, total_time, mean_time FROM pg_stat_statements ORDER BY total_time DESC LIMIT 10;"

# Analyze table
psql -d oracle_db -c "ANALYZE price_history;"

# Refresh materialized view
psql -d oracle_db -c "REFRESH MATERIALIZED VIEW CONCURRENTLY price_analytics_hourly;"
```

---

## Security Checklist

- [ ] Change all default passwords
- [ ] Enable SSL/TLS for PostgreSQL
- [ ] Enable SSL/TLS for Redis
- [ ] Configure firewall rules
- [ ] Implement API rate limiting
- [ ] Add API key authentication
- [ ] Enable CORS appropriately
- [ ] Set up monitoring alerts
- [ ] Configure automated backups
- [ ] Review and audit logs regularly

---

## Support

For deployment support:
- GitHub Issues: [repository-url]
- Documentation: See `ARCHITECTURE.md` and `API.md`
- Email: support@example.com
