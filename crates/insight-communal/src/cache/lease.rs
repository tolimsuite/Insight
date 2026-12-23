//! Redis-backed renewable leader lease.

use std::time::Duration;

use async_trait::async_trait;
use insight_application::coordination::{CoordinationError, LeaderLease};
use redis::aio::ConnectionManager;
use uuid::Uuid;

const RENEW_SCRIPT: &str = "if redis.call('GET', KEYS[1]) == ARGV[1] then return redis.call('PEXPIRE', KEYS[1], ARGV[2]) else return 0 end";
const RELEASE_SCRIPT: &str = "if redis.call('GET', KEYS[1]) == ARGV[1] then return redis.call('DEL', KEYS[1]) else return 0 end";

/// A finite-TTL Redis leader lease owned by one random unique token.
#[derive(Clone)]
pub struct RedisLeaderLease {
    connection: ConnectionManager,
    key: String,
    token: String,
    ttl_ms: u64,
}

impl RedisLeaderLease {
    /// Connect to Redis and create a lease for `key` with a finite millisecond TTL.
    pub async fn connect(
        url: &str,
        key: impl Into<String>,
        ttl: Duration,
    ) -> Result<Self, CoordinationError> {
        let ttl_ms = u64::try_from(ttl.as_millis())
            .map_err(|_| CoordinationError("redis lease TTL is out of range".to_string()))?;
        if ttl_ms == 0 {
            return Err(CoordinationError(
                "redis lease TTL must be greater than zero".to_string(),
            ));
        }
        let client = redis::Client::open(url)
            .map_err(|error| CoordinationError(format!("open redis client: {error}")))?;
        let connection = client
            .get_connection_manager()
            .await
            .map_err(|error| CoordinationError(format!("connect redis: {error}")))?;
        Ok(Self {
            connection,
            key: key.into(),
            token: Uuid::now_v7().to_string(),
            ttl_ms,
        })
    }
}

#[async_trait]
impl LeaderLease for RedisLeaderLease {
    async fn try_acquire(&self) -> Result<bool, CoordinationError> {
        let mut connection = self.connection.clone();
        let result: Option<String> = redis::cmd("SET")
            .arg(&self.key)
            .arg(&self.token)
            .arg("NX")
            .arg("PX")
            .arg(self.ttl_ms)
            .query_async(&mut connection)
            .await
            .map_err(|error| CoordinationError(format!("acquire redis lease: {error}")))?;
        Ok(result.as_deref() == Some("OK"))
    }

    async fn renew(&self) -> Result<bool, CoordinationError> {
        let mut connection = self.connection.clone();
        let result: i64 = redis::Script::new(RENEW_SCRIPT)
            .key(&self.key)
            .arg(&self.token)
            .arg(self.ttl_ms)
            .invoke_async(&mut connection)
            .await
            .map_err(|error| CoordinationError(format!("renew redis lease: {error}")))?;
        Ok(result == 1)
    }

    async fn release(&self) -> Result<(), CoordinationError> {
        let mut connection = self.connection.clone();
        let _: i64 = redis::Script::new(RELEASE_SCRIPT)
            .key(&self.key)
            .arg(&self.token)
            .invoke_async(&mut connection)
            .await
            .map_err(|error| CoordinationError(format!("release redis lease: {error}")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lease_scripts_compare_owner_tokens_atomically() {
        assert!(RENEW_SCRIPT.contains("GET"));
        assert!(RENEW_SCRIPT.contains("PEXPIRE"));
        assert!(RELEASE_SCRIPT.contains("GET"));
        assert!(RELEASE_SCRIPT.contains("DEL"));
        assert!(RENEW_SCRIPT.contains("ARGV[1]"));
        assert!(RELEASE_SCRIPT.contains("ARGV[1]"));
    }
}
