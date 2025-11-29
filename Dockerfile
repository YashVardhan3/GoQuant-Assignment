FROM rust:1.75-slim as builder

# Install dependencies
RUN apt-get update && \
    apt-get install -y pkg-config libssl-dev && \
    rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Copy manifests
COPY Cargo.toml Cargo.toml
COPY services/oracle-service/Cargo.toml services/oracle-service/Cargo.toml

# Copy source code
COPY services/oracle-service/src services/oracle-service/src

# Build release binary
WORKDIR /app/services/oracle-service
RUN cargo build --release

# Runtime stage
FROM debian:bookworm-slim

# Install runtime dependencies
RUN apt-get update && \
    apt-get install -y libssl3 ca-certificates && \
    rm -rf /var/lib/apt/lists/*

# Create non-root user
RUN useradd -m -u 1000 -s /bin/bash oracle

# Copy binary from builder
COPY --from=builder /app/services/oracle-service/target/release/oracle-service /usr/local/bin/oracle-service

# Set ownership
RUN chown oracle:oracle /usr/local/bin/oracle-service

# Switch to non-root user
USER oracle
WORKDIR /home/oracle

# Expose port
EXPOSE 8080

# Health check
HEALTHCHECK --interval=30s --timeout=10s --start-period=5s --retries=3 \
  CMD curl -f http://localhost:8080/health || exit 1

# Run the service
CMD ["oracle-service"]
