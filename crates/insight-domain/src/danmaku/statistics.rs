//! Pure danmaku statistics aggregation.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{DanmakuKind, DanmakuMessage};

/// Tuning options for [`compute_danmaku_statistics`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DanmakuStatisticsOptions {
    /// Number of top words returned.
    pub top_words: usize,
    /// Number of top gifts returned.
    pub top_gifts: usize,
    /// Maximum number of high-energy moments returned.
    pub max_highlights: usize,
    /// Rolling window used to estimate peak active viewers.
    pub active_window_secs: u64,
}

impl Default for DanmakuStatisticsOptions {
    fn default() -> Self {
        Self {
            top_words: 20,
            top_gifts: 10,
            max_highlights: 5,
            active_window_secs: 300,
        }
    }
}

/// Aggregated statistics for one room or live-session message set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanmakuStatistics {
    /// Total messages across every category.
    pub total_count: u64,
    /// Chat messages.
    pub chat_count: u64,
    /// Gift notifications.
    pub gift_count: u64,
    /// SuperChat messages.
    pub super_chat_count: u64,
    /// Guard purchase notifications.
    pub guard_count: u64,
    /// Viewer enter notifications.
    pub enter_count: u64,
    /// Exact number of distinct senders.
    pub unique_senders: u64,
    /// Peak distinct senders observed within `active_window_secs`.
    pub active_viewer_estimate: u64,
    /// Total value of gifts and guards in milli-yuan.
    pub total_gift_value_milli_yuan: i64,
    /// Total SuperChat value in milli-yuan.
    pub total_super_chat_value_milli_yuan: i64,
    /// Per-minute buckets ordered chronologically.
    pub timeline: Vec<DanmakuMinuteBucket>,
    /// Most frequent tokens across chat and SuperChat content.
    pub top_words: Vec<DanmakuWordCount>,
    /// Gifts and guards aggregated by name.
    pub top_gifts: Vec<DanmakuGiftSummary>,
    /// Highest-volume minutes, ordered chronologically.
    pub high_energy_moments: Vec<DanmakuHighlight>,
    /// Earliest message timestamp.
    pub start_time: Option<DateTime<Utc>>,
    /// Latest message timestamp.
    pub end_time: Option<DateTime<Utc>>,
    /// Time between `start_time` and `end_time` in seconds.
    pub duration_secs: u64,
}

/// Counts for one UTC minute.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanmakuMinuteBucket {
    /// Start of the UTC minute.
    pub minute_start: DateTime<Utc>,
    /// Total messages in the minute.
    pub total_count: u64,
    /// Chat messages in the minute.
    pub chat_count: u64,
    /// Gift notifications in the minute.
    pub gift_count: u64,
    /// SuperChat messages in the minute.
    pub super_chat_count: u64,
    /// Guard notifications in the minute.
    pub guard_count: u64,
    /// Enter notifications in the minute.
    pub enter_count: u64,
    /// Distinct senders in the minute.
    pub unique_senders: u64,
}

/// One token frequency entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanmakuWordCount {
    /// Token text.
    pub word: String,
    /// Observed occurrences.
    pub count: u64,
}

/// One gift/guard aggregation entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanmakuGiftSummary {
    /// Gift or guard display name.
    pub name: String,
    /// Total item count.
    pub count: u64,
    /// Total value in milli-yuan.
    pub total_value_milli_yuan: i64,
}

/// A high-activity minute.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanmakuHighlight {
    /// Minute containing the activity peak.
    pub minute_start: DateTime<Utc>,
    /// Total messages in the minute.
    pub message_count: u64,
    /// Distinct senders in the minute.
    pub unique_senders: u64,
}

/// Persisted statistics snapshot for a room/session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanmakuStatsSnapshot {
    /// Snapshot identifier.
    pub id: Uuid,
    /// Room the snapshot belongs to.
    pub room_id: Uuid,
    /// Live session covered, when scoped to a session.
    pub live_session_id: Option<Uuid>,
    /// When the snapshot was captured.
    pub captured_at: DateTime<Utc>,
    /// Captured statistics.
    pub statistics: DanmakuStatistics,
}

impl DanmakuStatsSnapshot {
    /// Create a new snapshot with a time-ordered identifier.
    pub fn new(
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        captured_at: DateTime<Utc>,
        statistics: DanmakuStatistics,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            room_id,
            live_session_id,
            captured_at,
            statistics,
        }
    }
}

/// Compute statistics from stored messages.
pub fn compute_danmaku_statistics(
    messages: &[DanmakuMessage],
    options: &DanmakuStatisticsOptions,
) -> DanmakuStatistics {
    let mut statistics = DanmakuStatistics {
        total_count: 0,
        chat_count: 0,
        gift_count: 0,
        super_chat_count: 0,
        guard_count: 0,
        enter_count: 0,
        unique_senders: 0,
        active_viewer_estimate: 0,
        total_gift_value_milli_yuan: 0,
        total_super_chat_value_milli_yuan: 0,
        timeline: Vec::new(),
        top_words: Vec::new(),
        top_gifts: Vec::new(),
        high_energy_moments: Vec::new(),
        start_time: None,
        end_time: None,
        duration_secs: 0,
    };
    if messages.is_empty() {
        return statistics;
    }

    let mut senders = HashSet::new();
    let mut words: HashMap<String, u64> = HashMap::new();
    let mut gifts: HashMap<String, (u64, i64)> = HashMap::new();
    let mut buckets: BTreeMap<DateTime<Utc>, BucketAccumulator> = BTreeMap::new();
    let mut first_time: Option<DateTime<Utc>> = None;
    let mut last_time: Option<DateTime<Utc>> = None;
    let mut sender_events: Vec<(DateTime<Utc>, String)> = Vec::new();

    for message in messages {
        statistics.total_count = statistics.total_count.saturating_add(1);
        match message.kind {
            DanmakuKind::Chat => statistics.chat_count = statistics.chat_count.saturating_add(1),
            DanmakuKind::Gift => statistics.gift_count = statistics.gift_count.saturating_add(1),
            DanmakuKind::SuperChat => {
                statistics.super_chat_count = statistics.super_chat_count.saturating_add(1);
            }
            DanmakuKind::Guard => statistics.guard_count = statistics.guard_count.saturating_add(1),
            DanmakuKind::Enter => statistics.enter_count = statistics.enter_count.saturating_add(1),
        }

        first_time = Some(match first_time {
            Some(current) if current <= message.received_at => current,
            _ => message.received_at,
        });
        last_time = Some(match last_time {
            Some(current) if current >= message.received_at => current,
            _ => message.received_at,
        });

        let sender = message.sender_key();
        if let Some(sender) = &sender {
            senders.insert(sender.clone());
            sender_events.push((message.received_at, sender.clone()));
        }

        let minute = truncate_to_minute(message.received_at);
        let bucket = buckets.entry(minute).or_default();
        bucket.total_count = bucket.total_count.saturating_add(1);
        match message.kind {
            DanmakuKind::Chat => bucket.chat_count = bucket.chat_count.saturating_add(1),
            DanmakuKind::Gift => bucket.gift_count = bucket.gift_count.saturating_add(1),
            DanmakuKind::SuperChat => {
                bucket.super_chat_count = bucket.super_chat_count.saturating_add(1);
            }
            DanmakuKind::Guard => bucket.guard_count = bucket.guard_count.saturating_add(1),
            DanmakuKind::Enter => bucket.enter_count = bucket.enter_count.saturating_add(1),
        }
        if let Some(sender) = sender {
            bucket.senders.insert(sender);
        }

        match message.kind {
            DanmakuKind::Gift | DanmakuKind::Guard => {
                let count = u64::from(message.gift_count.unwrap_or(1).max(1));
                let unit_price = message.price_milli_yuan.unwrap_or(0).max(0);
                let total_value = unit_price.saturating_mul(count as i64);
                let name = gift_display_name(message);
                let entry = gifts.entry(name).or_insert((0, 0));
                entry.0 = entry.0.saturating_add(count);
                entry.1 = entry.1.saturating_add(total_value);
                statistics.total_gift_value_milli_yuan = statistics
                    .total_gift_value_milli_yuan
                    .saturating_add(total_value);
            }
            DanmakuKind::SuperChat => {
                let price = message.price_milli_yuan.unwrap_or(0).max(0);
                statistics.total_super_chat_value_milli_yuan = statistics
                    .total_super_chat_value_milli_yuan
                    .saturating_add(price);
            }
            DanmakuKind::Chat | DanmakuKind::Enter => {}
        }

        if matches!(message.kind, DanmakuKind::Chat | DanmakuKind::SuperChat) {
            for word in tokenize_danmaku_content(&message.content) {
                let entry = words.entry(word).or_insert(0);
                *entry = entry.saturating_add(1);
            }
        }
    }

    statistics.unique_senders = senders.len() as u64;
    statistics.active_viewer_estimate =
        peak_active_senders(sender_events, options.active_window_secs);
    if let (Some(start), Some(end)) = (first_time, last_time) {
        statistics.start_time = Some(start);
        statistics.end_time = Some(end);
        statistics.duration_secs = end.signed_duration_since(start).num_seconds().max(0) as u64;
    }

    statistics.timeline = buckets
        .into_iter()
        .map(|(minute_start, bucket)| DanmakuMinuteBucket {
            minute_start,
            total_count: bucket.total_count,
            chat_count: bucket.chat_count,
            gift_count: bucket.gift_count,
            super_chat_count: bucket.super_chat_count,
            guard_count: bucket.guard_count,
            enter_count: bucket.enter_count,
            unique_senders: bucket.senders.len() as u64,
        })
        .collect();

    let mut words: Vec<DanmakuWordCount> = words
        .into_iter()
        .map(|(word, count)| DanmakuWordCount { word, count })
        .collect();
    words.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.word.cmp(&b.word)));
    words.truncate(options.top_words);
    statistics.top_words = words;

    let mut gifts: Vec<DanmakuGiftSummary> = gifts
        .into_iter()
        .map(
            |(name, (count, total_value_milli_yuan))| DanmakuGiftSummary {
                name,
                count,
                total_value_milli_yuan,
            },
        )
        .collect();
    gifts.sort_by(|a, b| {
        b.total_value_milli_yuan
            .cmp(&a.total_value_milli_yuan)
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| a.name.cmp(&b.name))
    });
    gifts.truncate(options.top_gifts);
    statistics.top_gifts = gifts;

    if options.max_highlights > 0 {
        let mut ranked = statistics.timeline.clone();
        ranked.sort_by(|a, b| {
            b.total_count
                .cmp(&a.total_count)
                .then_with(|| a.minute_start.cmp(&b.minute_start))
        });
        ranked.truncate(options.max_highlights);
        let mut highlights: Vec<DanmakuHighlight> = ranked
            .into_iter()
            .map(|bucket| DanmakuHighlight {
                minute_start: bucket.minute_start,
                message_count: bucket.total_count,
                unique_senders: bucket.unique_senders,
            })
            .collect();
        highlights.sort_by_key(|highlight| highlight.minute_start);
        statistics.high_energy_moments = highlights;
    }

    statistics
}

#[derive(Default)]
struct BucketAccumulator {
    total_count: u64,
    chat_count: u64,
    gift_count: u64,
    super_chat_count: u64,
    guard_count: u64,
    enter_count: u64,
    senders: HashSet<String>,
}

fn truncate_to_minute(timestamp: DateTime<Utc>) -> DateTime<Utc> {
    timestamp
        .with_second(0)
        .and_then(|value| value.with_nanosecond(0))
        .expect("zero second and nanosecond are valid UTC values")
}

fn gift_display_name(message: &DanmakuMessage) -> String {
    if let Some(name) = &message.gift_name {
        return name.clone();
    }
    if message.kind == DanmakuKind::Guard {
        return match message.guard_level {
            Some(1) => "总督".to_string(),
            Some(2) => "提督".to_string(),
            Some(3) => "舰长".to_string(),
            _ => "航海".to_string(),
        };
    }
    "礼物".to_string()
}

fn peak_active_senders(mut events: Vec<(DateTime<Utc>, String)>, window_secs: u64) -> u64 {
    if events.is_empty() {
        return 0;
    }
    events.sort_by_key(|a| a.0);
    let window_ms = i128::from(window_secs).saturating_mul(1000);
    let mut counts: HashMap<&str, u32> = HashMap::new();
    let mut distinct: usize = 0;
    let mut peak: usize = 0;
    let mut left = 0usize;
    for right in 0..events.len() {
        let right_time = events[right].0;
        let entry = counts.entry(events[right].1.as_str()).or_insert(0);
        if *entry == 0 {
            distinct += 1;
        }
        *entry = entry.saturating_add(1);
        while left <= right {
            let elapsed = right_time
                .signed_duration_since(events[left].0)
                .num_milliseconds();
            if i128::from(elapsed) <= window_ms {
                break;
            }
            if let Some(count) = counts.get_mut(events[left].1.as_str()) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    distinct = distinct.saturating_sub(1);
                }
            }
            left += 1;
        }
        peak = peak.max(distinct);
    }
    peak as u64
}

/// Tokenize chat content into lowercase English/word tokens and CJK bigrams.
pub fn tokenize_danmaku_content(content: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut cjk: Vec<char> = Vec::new();
    for ch in content.chars() {
        if is_cjk(ch) {
            flush_word(&mut word, &mut tokens);
            cjk.push(ch);
        } else if ch.is_alphanumeric() {
            flush_cjk(&mut cjk, &mut tokens);
            word.extend(ch.to_lowercase());
        } else {
            flush_word(&mut word, &mut tokens);
            flush_cjk(&mut cjk, &mut tokens);
        }
    }
    flush_word(&mut word, &mut tokens);
    flush_cjk(&mut cjk, &mut tokens);
    tokens
}

fn flush_word(word: &mut String, tokens: &mut Vec<String>) {
    if word.chars().count() >= 2 {
        tokens.push(std::mem::take(word));
    } else {
        word.clear();
    }
}

fn flush_cjk(cjk: &mut Vec<char>, tokens: &mut Vec<String>) {
    match cjk.len() {
        0 => {}
        1 => tokens.push(cjk[0].to_string()),
        _ => {
            for pair in cjk.windows(2) {
                let mut token = String::with_capacity(2);
                token.push(pair[0]);
                token.push(pair[1]);
                tokens.push(token);
            }
        }
    }
    cjk.clear();
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch,
        '\u{3040}'..='\u{30FF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::danmaku::DanmakuKind;
    use chrono::{TimeDelta, TimeZone};

    fn at(second: i64) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 0).single().unwrap() + TimeDelta::seconds(second)
    }

    fn message(
        room_id: Uuid,
        kind: DanmakuKind,
        sender: &str,
        content: &str,
        second: i64,
    ) -> DanmakuMessage {
        let mut message = DanmakuMessage::new_event(
            room_id,
            None,
            None,
            Some(sender.to_string()),
            content.to_string(),
            at(second),
            kind,
        )
        .unwrap();
        if kind == DanmakuKind::Gift {
            message = message
                .with_gift(Some("Rocket".to_string()), Some(2), Some(5_000))
                .unwrap();
        }
        message
    }

    #[test]
    fn tokenizes_english_words_and_chinese_bigrams() {
        let tokens = tokenize_danmaku_content("Hello hello 你好 主播好!");
        assert!(tokens.contains(&"hello".to_string()));
        assert!(tokens.contains(&"你好".to_string()));
        assert!(tokens.contains(&"主播".to_string()));
        assert_eq!(tokens.iter().filter(|token| *token == "hello").count(), 2);
    }

    #[test]
    fn computes_timeline_senders_words_gifts_and_highlights() {
        let room_id = Uuid::now_v7();
        let messages = vec![
            message(room_id, DanmakuKind::Chat, "A", "hello hello", 1),
            message(room_id, DanmakuKind::Chat, "A", "你好", 2),
            message(room_id, DanmakuKind::Gift, "B", "", 5),
            DanmakuMessage::new_event(
                room_id,
                None,
                None,
                Some("C".to_string()),
                "super".to_string(),
                at(61),
                DanmakuKind::SuperChat,
            )
            .unwrap()
            .with_gift(None, None, Some(30_000))
            .unwrap(),
            message(room_id, DanmakuKind::Chat, "B", "hello", 65),
        ];
        let stats = compute_danmaku_statistics(&messages, &DanmakuStatisticsOptions::default());
        assert_eq!(stats.total_count, 5);
        assert_eq!(stats.chat_count, 3);
        assert_eq!(stats.gift_count, 1);
        assert_eq!(stats.super_chat_count, 1);
        assert_eq!(stats.unique_senders, 3);
        assert_eq!(stats.total_gift_value_milli_yuan, 10_000);
        assert_eq!(stats.total_super_chat_value_milli_yuan, 30_000);
        assert_eq!(stats.timeline.len(), 2);
        assert_eq!(stats.timeline[0].total_count, 3);
        assert_eq!(stats.timeline[0].unique_senders, 2);
        assert_eq!(stats.timeline[1].total_count, 2);
        assert_eq!(stats.timeline[1].super_chat_count, 1);
        assert_eq!(
            stats.top_words[0],
            DanmakuWordCount {
                word: "hello".to_string(),
                count: 3
            }
        );
        assert_eq!(stats.top_gifts[0].name, "Rocket");
        assert_eq!(stats.top_gifts[0].count, 2);
        assert_eq!(stats.top_gifts[0].total_value_milli_yuan, 10_000);
        assert_eq!(stats.high_energy_moments.len(), 2);
        assert_eq!(
            stats.high_energy_moments[0].minute_start,
            truncate_to_minute(at(0))
        );
        assert_eq!(stats.active_viewer_estimate, 3);
        assert_eq!(stats.duration_secs, 64);
    }

    #[test]
    fn empty_input_produces_zero_statistics() {
        let stats = compute_danmaku_statistics(&[], &DanmakuStatisticsOptions::default());
        assert_eq!(stats.total_count, 0);
        assert!(stats.timeline.is_empty());
        assert!(stats.start_time.is_none());
        assert_eq!(stats.duration_secs, 0);
    }
}
