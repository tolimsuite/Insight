//! Live-stream platform selection.

use std::fmt;
use std::str::FromStr;

use crate::error::DomainError;

/// The streaming platforms supported by Insight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    /// Bilibili live rooms.
    Bilibili,
    /// Douyin live rooms.
    Douyin,
    /// Douyu live rooms.
    Douyu,
    /// Huya live rooms.
    Huya,
    /// Twitch channels.
    Twitch,
    /// TikTok live rooms.
    TikTok,
    /// SOOP (formerly AfreecaTV) live rooms.
    Soop,
    /// Bigo Live rooms.
    Bigo,
    /// AcFun live rooms.
    Acfun,
    /// PandaTV (pandalive.co.kr) rooms.
    Pandatv,
    /// Picarto channels.
    Picarto,
    /// RedBook / Xiaohongshu live rooms.
    Redbook,
    /// TwitCasting channels.
    Twitcasting,
    /// Weibo live rooms.
    Weibo,
    /// Streamlink fallback for platforms without a native extractor.
    Streamlink,
}

impl Platform {
    /// Every supported platform in stable display order.
    pub const ALL: [Self; 15] = [
        Self::Bilibili,
        Self::Douyin,
        Self::Douyu,
        Self::Huya,
        Self::Twitch,
        Self::TikTok,
        Self::Soop,
        Self::Bigo,
        Self::Acfun,
        Self::Pandatv,
        Self::Picarto,
        Self::Redbook,
        Self::Twitcasting,
        Self::Weibo,
        Self::Streamlink,
    ];

    /// Every supported platform.
    pub const fn all() -> [Self; 15] {
        Self::ALL
    }

    /// Stable identifier stored in the database and API DTOs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bilibili => "bilibili",
            Self::Douyin => "douyin",
            Self::Douyu => "douyu",
            Self::Huya => "huya",
            Self::Twitch => "twitch",
            Self::TikTok => "tiktok",
            Self::Soop => "soop",
            Self::Bigo => "bigo",
            Self::Acfun => "acfun",
            Self::Pandatv => "pandatv",
            Self::Picarto => "picarto",
            Self::Redbook => "redbook",
            Self::Twitcasting => "twitcasting",
            Self::Weibo => "weibo",
            Self::Streamlink => "streamlink",
        }
    }

    /// Human-readable platform name for user interfaces.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Bilibili => "Bilibili",
            Self::Douyin => "Douyin",
            Self::Douyu => "Douyu",
            Self::Huya => "Huya",
            Self::Twitch => "Twitch",
            Self::TikTok => "TikTok",
            Self::Soop => "SOOP",
            Self::Bigo => "Bigo Live",
            Self::Acfun => "AcFun",
            Self::Pandatv => "PandaTV",
            Self::Picarto => "Picarto",
            Self::Redbook => "RedBook",
            Self::Twitcasting => "TwitCasting",
            Self::Weibo => "Weibo",
            Self::Streamlink => "Streamlink",
        }
    }

    /// Whether the platform has a realtime danmaku provider.
    pub const fn supports_danmaku(self) -> bool {
        matches!(
            self,
            Self::Bilibili
                | Self::Douyin
                | Self::Douyu
                | Self::Huya
                | Self::Twitch
                | Self::TikTok
                | Self::Soop
                | Self::Bigo
                | Self::Redbook
                | Self::Twitcasting
        )
    }

    /// Detect the platform from a public room URL.
    ///
    /// Unknown HTTP(S) URLs fall back to [`Self::Streamlink`]. Returns `None` when
    /// `url` does not look like an absolute HTTP(S) URL or hostname.
    pub fn detect_from_url(url: &str) -> Option<Self> {
        let (host, _) = parse_url(url)?;
        if host_matches(&host, "bilibili.com") {
            return Some(Self::Bilibili);
        }
        if host_matches(&host, "douyin.com") {
            return Some(Self::Douyin);
        }
        if host_matches(&host, "douyu.com") {
            return Some(Self::Douyu);
        }
        if host_matches(&host, "huya.com") {
            return Some(Self::Huya);
        }
        if host_matches(&host, "twitch.tv") {
            return Some(Self::Twitch);
        }
        if host_matches(&host, "tiktok.com") {
            return Some(Self::TikTok);
        }
        if host_matches(&host, "sooplive.co.kr")
            || host_matches(&host, "sooplive.com")
            || host_matches(&host, "afreecatv.com")
        {
            return Some(Self::Soop);
        }
        if host_matches(&host, "bigo.tv") {
            return Some(Self::Bigo);
        }
        if host_matches(&host, "acfun.cn") {
            return Some(Self::Acfun);
        }
        if host_matches(&host, "pandalive.co.kr") {
            return Some(Self::Pandatv);
        }
        if host_matches(&host, "picarto.tv") {
            return Some(Self::Picarto);
        }
        if host_matches(&host, "xiaohongshu.com")
            || host_matches(&host, "rednote.com")
            || host_matches(&host, "xhslink.com")
            || host_matches(&host, "xhslink.cn")
        {
            return Some(Self::Redbook);
        }
        if host_matches(&host, "twitcasting.tv") {
            return Some(Self::Twitcasting);
        }
        if host_matches(&host, "weibo.com") || host_matches(&host, "weibo.cn") {
            return Some(Self::Weibo);
        }
        Some(Self::Streamlink)
    }

    /// Detect the platform and extract the room identifier from a room URL.
    pub fn detect_room_from_url(url: &str) -> Option<(Self, String)> {
        let platform = Self::detect_from_url(url)?;
        let room_id = platform.room_id_from_url(url)?;
        Some((platform, room_id))
    }

    /// Build a canonical public room URL from a platform room identifier.
    ///
    /// Returns `None` when the identifier is empty or the platform requires a
    /// full URL instead of an identifier.
    pub fn default_room_url(&self, platform_room_id: &str) -> Option<String> {
        let id = platform_room_id.trim();
        if id.is_empty() {
            return None;
        }
        let url = match self {
            Self::Bilibili => format!("https://live.bilibili.com/{id}"),
            Self::Douyin => format!("https://live.douyin.com/{id}"),
            Self::Douyu => format!("https://www.douyu.com/{id}"),
            Self::Huya => format!("https://www.huya.com/{id}"),
            Self::Twitch => format!("https://www.twitch.tv/{id}"),
            Self::TikTok => {
                let handle = id.strip_prefix('@').unwrap_or(id);
                format!("https://www.tiktok.com/@{handle}/live")
            }
            Self::Soop => format!("https://play.sooplive.co.kr/{id}"),
            Self::Bigo => format!("https://www.bigo.tv/{id}"),
            Self::Acfun => format!("https://live.acfun.cn/live/{id}"),
            Self::Pandatv => format!("https://www.pandalive.co.kr/play/{id}"),
            Self::Picarto => format!("https://picarto.tv/{id}"),
            Self::Redbook => format!("https://www.xiaohongshu.com/livestream/{id}"),
            Self::Twitcasting => format!("https://twitcasting.tv/{id}"),
            Self::Weibo => {
                if id.contains(':') {
                    format!("https://weibo.com/l/wblive/p/show/{id}")
                } else {
                    format!("https://weibo.com/u/{id}")
                }
            }
            Self::Streamlink => {
                if id.starts_with("http://") || id.starts_with("https://") {
                    return Some(id.to_owned());
                }
                return None;
            }
        };
        Some(url)
    }

    /// Extract a room identifier from a URL for this platform, when practical.
    pub fn room_id_from_url(&self, url: &str) -> Option<String> {
        let (host, path) = parse_url(url)?;
        let segments = path_segments(path);
        match self {
            Self::Bilibili | Self::Douyu | Self::Acfun => first_numeric(&segments),
            Self::Douyin => segments.first().map(|id| (*id).to_owned()),
            Self::Huya | Self::Picarto | Self::Soop | Self::Twitcasting => {
                segments.first().map(|id| (*id).to_owned())
            }
            Self::Twitch => segments.first().map(|id| id.to_ascii_lowercase()),
            Self::TikTok => {
                let handle = segments.first()?;
                let live_segment = segments.get(1)?;
                (handle.starts_with('@') && live_segment.eq_ignore_ascii_case("live"))
                    .then(|| (*handle).to_owned())
            }
            Self::Bigo => {
                let first = *segments.first()?;
                if first.len() == 2
                    && first.bytes().all(|byte| byte.is_ascii_lowercase())
                    && let Some(second) = segments.get(1)
                {
                    Some((*second).to_owned())
                } else {
                    Some(first.to_owned())
                }
            }
            Self::Pandatv => {
                let play = segments
                    .iter()
                    .position(|segment| segment.eq_ignore_ascii_case("play"))?;
                segments.get(play + 1).map(|id| (*id).to_owned())
            }
            Self::Redbook => {
                if host_matches(&host, "xhslink.com") || host_matches(&host, "xhslink.cn") {
                    // Share links require an HTTP redirect before the room id is known.
                    return None;
                }
                let livestream = segments
                    .iter()
                    .position(|segment| segment.eq_ignore_ascii_case("livestream"))?;
                let next = *segments.get(livestream + 1)?;
                if next.starts_with("dynpath") {
                    segments.get(livestream + 2).map(|id| (*id).to_owned())
                } else {
                    Some(next.to_owned())
                }
            }
            Self::Weibo => {
                if let Some(show) = segments
                    .iter()
                    .position(|segment| segment.eq_ignore_ascii_case("show"))
                {
                    return segments.get(show + 1).map(|id| (*id).to_owned());
                }
                if let Some(profile) = segments.iter().position(|segment| {
                    segment.eq_ignore_ascii_case("u") || segment.eq_ignore_ascii_case("profile")
                }) {
                    return segments.get(profile + 1).map(|id| (*id).to_owned());
                }
                first_numeric(&segments)
            }
            Self::Streamlink => None,
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for Platform {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return Err(DomainError::Empty { field: "platform" });
        }
        for platform in Self::ALL {
            if trimmed.eq_ignore_ascii_case(platform.as_str()) {
                return Ok(platform);
            }
        }
        Err(DomainError::UnsupportedPlatform(trimmed.to_string()))
    }
}

/// Extract the lowercase host and the path (without a leading slash) from a URL.
fn parse_url(value: &str) -> Option<(String, &str)> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let remainder = if let Some((scheme, rest)) = trimmed.split_once("://") {
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return None;
        }
        rest
    } else if let Some(rest) = trimmed.strip_prefix("//") {
        rest
    } else {
        trimmed
    };
    let without_suffix = remainder.split(['?', '#']).next().unwrap_or("");
    let (authority, path) = without_suffix
        .split_once('/')
        .unwrap_or((without_suffix, ""));
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let host = authority
        .split(':')
        .next()
        .unwrap_or(authority)
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if host.is_empty() || !host.contains('.') || host.chars().any(char::is_whitespace) {
        return None;
    }
    Some((host, path))
}

fn host_matches(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

fn path_segments(path: &str) -> Vec<&str> {
    path.split('/')
        .filter(|segment| !segment.is_empty())
        .collect()
}

fn first_numeric(segments: &[&str]) -> Option<String> {
    segments
        .iter()
        .find(|segment| !segment.is_empty() && segment.bytes().all(|byte| byte.is_ascii_digit()))
        .map(|segment| (*segment).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_every_stable_platform_id() {
        let expected = [
            "bilibili",
            "douyin",
            "douyu",
            "huya",
            "twitch",
            "tiktok",
            "soop",
            "bigo",
            "acfun",
            "pandatv",
            "picarto",
            "redbook",
            "twitcasting",
            "weibo",
            "streamlink",
        ];
        assert_eq!(Platform::all().len(), expected.len());
        for (platform, id) in Platform::all().into_iter().zip(expected) {
            assert_eq!(platform.as_str(), id);
            assert_eq!(platform.to_string(), id);
            assert_eq!(id.parse::<Platform>(), Ok(platform));
            assert_eq!(id.to_ascii_uppercase().parse::<Platform>(), Ok(platform));
            assert!(!platform.display_name().is_empty());
        }
        assert_eq!(Platform::all(), Platform::ALL);
    }

    #[test]
    fn supports_douyin_and_rejects_unknown_platforms() {
        assert_eq!("douyin".parse::<Platform>(), Ok(Platform::Douyin));
        assert_eq!(Platform::Douyin.as_str(), "douyin");
        assert_eq!(
            "".parse::<Platform>(),
            Err(DomainError::Empty { field: "platform" })
        );
        let error = "kuaishou"
            .parse::<Platform>()
            .expect_err("kuaishou is not supported");
        assert_eq!(
            error,
            DomainError::UnsupportedPlatform("kuaishou".to_string())
        );
    }

    #[test]
    fn reports_danmaku_capability_per_platform() {
        for platform in Platform::all() {
            let supported = matches!(
                platform,
                Platform::Bilibili
                    | Platform::Douyin
                    | Platform::Douyu
                    | Platform::Huya
                    | Platform::Twitch
                    | Platform::TikTok
                    | Platform::Soop
                    | Platform::Bigo
                    | Platform::Redbook
                    | Platform::Twitcasting
            );
            assert_eq!(platform.supports_danmaku(), supported, "{platform}");
        }
        assert!(!Platform::Acfun.supports_danmaku());
        assert!(!Platform::Weibo.supports_danmaku());
        assert!(!Platform::Streamlink.supports_danmaku());
    }

    #[test]
    fn detects_platforms_from_public_room_urls() {
        let cases = [
            ("https://live.bilibili.com/12345", Platform::Bilibili),
            ("https://live.douyin.com/12345", Platform::Douyin),
            ("https://www.douyu.com/12345", Platform::Douyu),
            ("https://www.huya.com/abc", Platform::Huya),
            ("https://www.twitch.tv/SomeChannel", Platform::Twitch),
            ("https://www.tiktok.com/@someone/live", Platform::TikTok),
            ("https://play.sooplive.co.kr/bj", Platform::Soop),
            ("https://www.bigo.tv/12345", Platform::Bigo),
            ("https://live.acfun.cn/live/123", Platform::Acfun),
            ("https://www.pandalive.co.kr/play/abc", Platform::Pandatv),
            ("https://picarto.tv/artist", Platform::Picarto),
            (
                "https://www.xiaohongshu.com/livestream/abc",
                Platform::Redbook,
            ),
            ("https://twitcasting.tv/user", Platform::Twitcasting),
            ("https://weibo.com/u/12345", Platform::Weibo),
            ("https://example.com/live/1", Platform::Streamlink),
        ];
        for (url, platform) in cases {
            assert_eq!(Platform::detect_from_url(url), Some(platform), "{url}");
        }
        assert_eq!(
            Platform::detect_from_url("https://live.douyin.com/1"),
            Some(Platform::Douyin)
        );
        assert_eq!(Platform::detect_from_url("not a url"), None);
        assert_eq!(Platform::detect_from_url("ftp://example.com/live"), None);
        assert_eq!(Platform::detect_from_url(""), None);
    }

    #[test]
    fn builds_default_room_urls() {
        let cases = [
            (Platform::Bilibili, "123", "https://live.bilibili.com/123"),
            (Platform::Douyin, "123", "https://live.douyin.com/123"),
            (Platform::Douyu, "123", "https://www.douyu.com/123"),
            (Platform::Huya, "abc", "https://www.huya.com/abc"),
            (Platform::Twitch, "Chan", "https://www.twitch.tv/Chan"),
            (
                Platform::TikTok,
                "someone",
                "https://www.tiktok.com/@someone/live",
            ),
            (
                Platform::TikTok,
                "@someone",
                "https://www.tiktok.com/@someone/live",
            ),
            (Platform::Soop, "bj", "https://play.sooplive.co.kr/bj"),
            (Platform::Bigo, "123", "https://www.bigo.tv/123"),
            (Platform::Acfun, "123", "https://live.acfun.cn/live/123"),
            (
                Platform::Pandatv,
                "abc",
                "https://www.pandalive.co.kr/play/abc",
            ),
            (Platform::Picarto, "artist", "https://picarto.tv/artist"),
            (
                Platform::Redbook,
                "room",
                "https://www.xiaohongshu.com/livestream/room",
            ),
            (Platform::Twitcasting, "user", "https://twitcasting.tv/user"),
            (Platform::Weibo, "123", "https://weibo.com/u/123"),
            (
                Platform::Weibo,
                "1022:123",
                "https://weibo.com/l/wblive/p/show/1022:123",
            ),
            (
                Platform::Streamlink,
                "https://example.com/live",
                "https://example.com/live",
            ),
        ];
        for (platform, id, expected) in cases {
            assert_eq!(
                platform.default_room_url(id).as_deref(),
                Some(expected),
                "{platform} {id}"
            );
        }
        assert_eq!(Platform::Douyin.default_room_url("   "), None);
        assert_eq!(Platform::Streamlink.default_room_url("not-a-url"), None);
    }

    #[test]
    fn extracts_room_ids_from_platform_urls() {
        let cases = [
            (
                "https://live.bilibili.com/12345?x=1",
                Platform::Bilibili,
                "12345",
            ),
            ("https://live.douyin.com/12345", Platform::Douyin, "12345"),
            ("https://www.douyu.com/12345", Platform::Douyu, "12345"),
            ("https://www.huya.com/abc", Platform::Huya, "abc"),
            (
                "https://www.twitch.tv/SomeChannel",
                Platform::Twitch,
                "somechannel",
            ),
            (
                "https://www.tiktok.com/@someone/live",
                Platform::TikTok,
                "@someone",
            ),
            ("https://play.sooplive.co.kr/bj", Platform::Soop, "bj"),
            ("https://www.bigo.tv/en/12345", Platform::Bigo, "12345"),
            ("https://live.acfun.cn/live/123", Platform::Acfun, "123"),
            (
                "https://www.pandalive.co.kr/play/abc",
                Platform::Pandatv,
                "abc",
            ),
            ("https://picarto.tv/artist", Platform::Picarto, "artist"),
            (
                "https://www.xiaohongshu.com/livestream/room",
                Platform::Redbook,
                "room",
            ),
            ("https://twitcasting.tv/user", Platform::Twitcasting, "user"),
            ("https://weibo.com/u/12345", Platform::Weibo, "12345"),
            (
                "https://weibo.com/l/wblive/p/show/1022:123",
                Platform::Weibo,
                "1022:123",
            ),
        ];
        for (url, platform, expected) in cases {
            assert_eq!(
                platform.room_id_from_url(url).as_deref(),
                Some(expected),
                "{url}"
            );
            assert_eq!(
                Platform::detect_room_from_url(url),
                Some((platform, expected.to_owned())),
                "{url}"
            );
        }
        assert_eq!(
            Platform::Streamlink.room_id_from_url("https://example.com/live"),
            None
        );
        assert_eq!(
            Platform::Redbook.room_id_from_url("https://xhslink.com/m/abc"),
            None
        );
        assert_eq!(
            Platform::TikTok.room_id_from_url("https://www.tiktok.com/@someone"),
            None
        );
    }
}
