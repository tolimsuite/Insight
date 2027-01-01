//! Live-platform collection adapters.

mod connection;
mod douyin;
mod douyin_danmaku;
mod multi_platform;
mod multi_platform_danmaku;

pub use connection::{
    ConnectionRateLimitConfig, PlatformConnectionError, PlatformConnectionResolver,
    RateLimitActive, ResolvedPlatformConnection,
};
pub use douyin::DouyinLiveProbe;
pub use douyin_danmaku::DouyinDanmakuSource;
pub use multi_platform::MultiPlatformLiveProbe;
pub use multi_platform_danmaku::MultiPlatformDanmakuSource;

/// Convenience alias for [`MultiPlatformLiveProbe`].
pub type MultiPlatformProbe = MultiPlatformLiveProbe;
