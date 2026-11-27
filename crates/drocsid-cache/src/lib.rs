//! Redis cache client and readiness probe for Drocsid.

use redis::AsyncCommands;
use thiserror::Error;

/// Errors raised by Redis operations.
#[derive(Debug, Error)]
pub enum CacheError {
    #[error("redis error: {0}")]
    Redis(#[from] redis::RedisError),
}

/// Thin wrapper around a multiplexed Redis connection manager.
#[derive(Clone)]
pub struct CacheClient {
    manager: redis::aio::ConnectionManager,
}

impl CacheClient {
    /// Connects to Redis using a self-reconnecting `ConnectionManager`.
    pub async fn connect(redis_url: &str) -> Result<Self, CacheError> {
        let client = redis::Client::open(redis_url)?;
        let manager = redis::aio::ConnectionManager::new(client).await?;
        Ok(Self { manager })
    }

    /// Sends a `PING` command to verify Redis connectivity.
    pub async fn ping(&self) -> Result<(), CacheError> {
        let mut conn = self.manager.clone();
        let _: String = conn.ping().await?;
        Ok(())
    }
}
