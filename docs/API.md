# Oracle Integration & Price Feed System - API Documentation

## Overview

The Oracle Service provides RESTful HTTP endpoints and WebSocket streams for accessing real-time and historical price data from multiple oracle sources.

**Base URL**: `http://localhost:8080`  
**WebSocket URL**: `ws://localhost:8080`

## Authentication

Currently, the API does not require authentication. For production deployment, implement API key authentication.

---

## REST API Endpoints

### 1. Health Check

Check the health status of the oracle service.

**Endpoint**: `GET /health`

**Response**:
```json
{
  "status": "healthy",
  "timestamp": 1234567890
}
```

**Status Codes**:
- `200 OK`: Service is healthy
- `503 Service Unavailable`: Service is unhealthy

---

### 2. Get Current Price

Retrieve the current cached price for a specific symbol.

**Endpoint**: `GET /oracle/price/:symbol`

**Parameters**:
- `symbol` (path): Trading symbol (e.g., `BTC_USD`, `ETH_USD`)

**Example Request**:
```http
GET /oracle/price/BTC_USD
```

**Response**:
```json
{
  "symbol": "BTC_USD",
  "price": 50000.00,
  "confidence_score": 0.98,
  "num_sources": 2,
  "timestamp": 1234567890,
  "cached_at": 1234567895
}
```

**Fields**:
- `symbol`: Trading pair symbol
- `price`: Current median price
- `confidence_score`: Confidence level (0.0 to 1.0)
- `num_sources`: Number of oracle sources used
- `timestamp`: Oracle price timestamp (Unix seconds)
- `cached_at`: Cache timestamp (Unix seconds)

**Status Codes**:
- `200 OK`: Price found
- `404 Not Found`: Symbol not found
- `500 Internal Server Error`: Server error

---

### 3. Get All Current Prices

Retrieve current prices for all tracked symbols.

**Endpoint**: `GET /oracle/prices`

**Example Request**:
```http
GET /oracle/prices
```

**Response**:
```json
[
  {
    "symbol": "BTC_USD",
    "price": 50000.00,
    "confidence_score": 0.98,
    "num_sources": 2,
    "timestamp": 1234567890,
    "cached_at": 1234567895
  },
  {
    "symbol": "ETH_USD",
    "price": 3000.00,
    "confidence_score": 0.97,
    "num_sources": 2,
    "timestamp": 1234567891,
    "cached_at": 1234567896
  }
]
```

**Status Codes**:
- `200 OK`: Prices retrieved successfully
- `500 Internal Server Error`: Server error

---

### 4. Get Price History

Retrieve historical price data for a specific symbol.

**Endpoint**: `GET /oracle/history/:symbol`

**Parameters**:
- `symbol` (path): Trading symbol
- `limit` (query, optional): Maximum number of records (default: 100, max: 1000)

**Example Request**:
```http
GET /oracle/history/BTC_USD?limit=50
```

**Response**:
```json
{
  "symbol": "BTC_USD",
  "history": [
    {
      "symbol": "BTC_USD",
      "price": 50100.00,
      "confidence_score": 0.98,
      "num_sources": 2,
      "timestamp": 1234567900
    },
    {
      "symbol": "BTC_USD",
      "price": 50000.00,
      "confidence_score": 0.97,
      "num_sources": 2,
      "timestamp": 1234567890
    }
  ],
  "count": 2
}
```

**Fields**:
- `symbol`: Trading pair symbol
- `history`: Array of historical price records (ordered newest first)
- `count`: Number of records returned

**Status Codes**:
- `200 OK`: History retrieved successfully
- `404 Not Found`: Symbol not found
- `500 Internal Server Error`: Server error

---

### 5. Get Statistics

Retrieve system-wide statistics.

**Endpoint**: `GET /oracle/stats`

**Example Request**:
```http
GET /oracle/stats
```

**Response**:
```json
{
  "cached_symbols": 50,
  "total_historical_records": 1250000,
  "timestamp": 1234567890
}
```

**Fields**:
- `cached_symbols`: Number of symbols currently cached
- `total_historical_records`: Total price records in database
- `timestamp`: Current server timestamp

**Status Codes**:
- `200 OK`: Stats retrieved successfully
- `500 Internal Server Error`: Server error

---

## WebSocket API

### Connection

WebSocket connections support real-time price streaming.

**Base URL**: `ws://localhost:8080`

### 1. Subscribe to All Price Updates

Receive real-time price updates for all symbols.

**Endpoint**: `WS /ws/prices`

**Example (JavaScript)**:
```javascript
const ws = new WebSocket('ws://localhost:8080/ws/prices');

ws.onopen = () => {
  console.log('Connected to price feed');
};

ws.onmessage = (event) => {
  const message = JSON.parse(event.data);
  console.log('Message type:', message.type);
  console.log('Data:', message.data);
};

ws.onerror = (error) => {
  console.error('WebSocket error:', error);
};

ws.onclose = () => {
  console.log('Disconnected from price feed');
};
```

**Messages Received**:

**Connection Message**:
```json
{
  "type": "connected",
  "data": {
    "message": "Connected to oracle price feed",
    "filter": "all"
  }
}
```

**Price Update Message**:
```json
{
  "type": "price_update",
  "data": {
    "symbol": "BTC_USD",
    "price": 50000.00,
    "timestamp": 1234567890,
    "confidence_score": 0.98
  }
}
```

---

### 2. Subscribe to Specific Symbol

Receive real-time price updates for a specific symbol only.

**Endpoint**: `WS /ws/prices/:symbol`

**Example (JavaScript)**:
```javascript
const ws = new WebSocket('ws://localhost:8080/ws/prices/BTC_USD');

ws.onmessage = (event) => {
  const message = JSON.parse(event.data);
  if (message.type === 'price_update') {
    console.log(`BTC/USD Price: $${message.data.price}`);
  }
};
```

**Connection Message**:
```json
{
  "type": "connected",
  "data": {
    "message": "Connected to oracle price feed",
    "filter": "BTC_USD"
  }
}
```

**Price Update Message** (same format as above, filtered to symbol)

---

### WebSocket Protocol

**Ping/Pong**:
The server responds to WebSocket ping frames with pong frames automatically.

**Heartbeat** (Client-side):
```javascript
setInterval(() => {
  if (ws.readyState === WebSocket.OPEN) {
    ws.send(JSON.stringify({ type: 'ping' }));
  }
}, 30000); // Every 30 seconds
```

**Reconnection Strategy**:
```javascript
function connect() {
  const ws = new WebSocket('ws://localhost:8080/ws/prices');
  
  ws.onclose = () => {
    console.log('Connection lost. Reconnecting in 5s...');
    setTimeout(connect, 5000);
  };
  
  return ws;
}
```

---

## Error Responses

All API errors follow this format:

```json
{
  "error": "Error message description",
  "status": 500
}
```

**Common Error Codes**:
- `400 Bad Request`: Invalid request parameters
- `404 Not Found`: Resource not found
- `500 Internal Server Error`: Server-side error
- `503 Service Unavailable`: Service is down or unhealthy

---

## Rate Limiting

**Current**: No rate limiting (development)  
**Production**: Implement rate limiting (e.g., 100 requests/minute per IP)

---

## Examples

### Python Example

```python
import requests
import json
from websocket import create_connection

# REST API - Get current price
response = requests.get('http://localhost:8080/oracle/price/BTC_USD')
price_data = response.json()
print(f"BTC/USD Price: ${price_data['price']}")

# WebSocket - Subscribe to updates
ws = create_connection('ws://localhost:8080/ws/prices/BTC_USD')

while True:
    result = ws.recv()
    message = json.loads(result)
    if message['type'] == 'price_update':
        print(f"Update: ${message['data']['price']}")
```

### TypeScript Example

```typescript
import axios from 'axios';
import WebSocket from 'ws';

// REST API
async function getCurrentPrice(symbol: string): Promise<number> {
  const response = await axios.get(
    `http://localhost:8080/oracle/price/${symbol}`
  );
  return response.data.price;
}

// WebSocket
function subscribeToPrices(symbol: string): void {
  const ws = new WebSocket(`ws://localhost:8080/ws/prices/${symbol}`);
  
  ws.on('message', (data: string) => {
    const message = JSON.parse(data);
    if (message.type === 'price_update') {
      console.log(`${symbol} Price: $${message.data.price}`);
    }
  });
}

// Usage
getCurrentPrice('BTC_USD').then(price => {
  console.log(`Current BTC/USD: $${price}`);
});

subscribeToPrices('ETH_USD');
```

### cURL Examples

```bash
# Get current price
curl http://localhost:8080/oracle/price/BTC_USD

# Get all prices
curl http://localhost:8080/oracle/prices

# Get price history
curl "http://localhost:8080/oracle/history/BTC_USD?limit=10"

# Health check
curl http://localhost:8080/health

# Get statistics
curl http://localhost:8080/oracle/stats
```

---

## Performance Notes

**Caching**:
- Prices are cached in Redis with 5-minute TTL
- Cache hit ratio typically > 95%
- Average response time: 10-50ms

**Rate Limits** (Recommended for Production):
- REST API: 100 requests/minute per IP
- WebSocket: 10 connections per IP
- Burst allowance: 20 requests

**Optimization Tips**:
1. Use WebSocket for real-time data instead of polling REST API
2. Cache responses on client-side with appropriate TTL
3. Use batch endpoints (`/oracle/prices`) instead of multiple single requests
4. Implement exponential backoff for retries

---

## Support

For API support and questions:
- GitHub Issues: [repository-url]
- API Documentation: This file
- System Architecture: See `ARCHITECTURE.md`
