//! Redis cache client and readiness probe for Raskol.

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

    /// Sets a key with a TTL in seconds.
    pub async fn set_ex(&self, key: &str, value: &str, ttl_secs: u64) -> Result<(), CacheError> {
        let mut conn = self.manager.clone();
        let _: () = conn.set_ex(key, value, ttl_secs).await?;
        Ok(())
    }

    /// Reads a key, returning `None` when it does not exist.
    pub async fn get(&self, key: &str) -> Result<Option<String>, CacheError> {
        let mut conn = self.manager.clone();
        Ok(conn.get(key).await?)
    }

    /// Deletes a key.
    pub async fn del(&self, key: &str) -> Result<(), CacheError> {
        let mut conn = self.manager.clone();
        let _: i64 = conn.del(key).await?;
        Ok(())
    }

    /// Increments a counter, setting its TTL on the first hit of the window.
    ///
    /// `INCR` and `EXPIRE` run in one Lua script so a key can never be left
    /// behind without a TTL, which would make a rate-limit window permanent.
    pub async fn incr_with_ttl(&self, key: &str, ttl_secs: u64) -> Result<u64, CacheError> {
        let mut conn = self.manager.clone();
        let script = redis::Script::new(
            "local n = redis.call('INCR', KEYS[1])
             if n == 1 then redis.call('EXPIRE', KEYS[1], ARGV[1]) end
             return n",
        );
        Ok(script
            .key(key)
            .arg(ttl_secs)
            .invoke_async(&mut conn)
            .await?)
    }
}
