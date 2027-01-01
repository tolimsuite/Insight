use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::notification::{
    DeliveryAttempt, DeliveryStatus, NotificationCategory, NotificationChannel,
    NotificationChannelConfig, NotificationEvent, NotificationEventKind, NotificationLanguage,
    NotificationPriority, NotificationStats, NotificationSubscriptions, WebhookConfig,
};
use insight_domain::ports::RepositoryError;
use serde_json::json;
use uuid::Uuid;

use super::*;

fn now() -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000, 0).unwrap()
}

fn webhook_config() -> NotificationChannelConfig {
    NotificationChannelConfig::Webhook(WebhookConfig::new("https://hook.example/notify"))
}

fn test_channel(
    name: &str,
    min_priority: NotificationPriority,
    subscriptions: NotificationSubscriptions,
) -> NotificationChannel {
    NotificationChannel::new(name, webhook_config(), now())
        .with_min_priority(min_priority)
        .with_subscriptions(subscriptions)
}

fn live_event(priority: NotificationPriority) -> NotificationEvent {
    NotificationEvent::new(
        NotificationEventKind::LiveStarted,
        priority,
        "Alice is live",
        "Alice started streaming",
        NotificationLanguage::En,
        now(),
    )
    .with_data(json!({"room": "Alice"}))
}

#[derive(Default)]
struct RepoState {
    channels: Vec<NotificationChannel>,
    events: Vec<NotificationEvent>,
    deliveries: Vec<DeliveryAttempt>,
    stats: NotificationStats,
}

#[derive(Default)]
struct MemoryRepository {
    state: Mutex<RepoState>,
}

impl MemoryRepository {
    fn with_channels(channels: Vec<NotificationChannel>) -> Self {
        let repository = Self::default();
        repository.state.lock().unwrap().channels = channels;
        repository
    }

    fn state(&self) -> std::sync::MutexGuard<'_, RepoState> {
        self.state.lock().unwrap()
    }
}

#[async_trait]
impl NotificationRepository for MemoryRepository {
    async fn list_channels(&self) -> Result<Vec<NotificationChannel>, RepositoryError> {
        Ok(self.state().channels.clone())
    }

    async fn find_channel(&self, id: Uuid) -> Result<Option<NotificationChannel>, RepositoryError> {
        Ok(self
            .state()
            .channels
            .iter()
            .find(|channel| channel.id == id)
            .cloned())
    }

    async fn upsert_channel(&self, channel: &NotificationChannel) -> Result<(), RepositoryError> {
        let mut state = self.state();
        if let Some(existing) = state.channels.iter_mut().find(|item| item.id == channel.id) {
            *existing = channel.clone();
        } else {
            state.channels.push(channel.clone());
        }
        Ok(())
    }

    async fn delete_channel(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let mut state = self.state();
        let before = state.channels.len();
        state.channels.retain(|channel| channel.id != id);
        Ok(state.channels.len() != before)
    }

    async fn insert_event(&self, event: &NotificationEvent) -> Result<(), RepositoryError> {
        self.state().events.push(event.clone());
        Ok(())
    }

    async fn find_event(&self, id: Uuid) -> Result<Option<NotificationEvent>, RepositoryError> {
        Ok(self
            .state()
            .events
            .iter()
            .find(|event| event.id == id)
            .cloned())
    }

    async fn list_events(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<NotificationEvent>, RepositoryError> {
        let state = self.state();
        let mut events = state.events.clone();
        events.sort_by(|left, right| {
            right
                .occurred_at
                .cmp(&left.occurred_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        Ok(events
            .into_iter()
            .skip(usize::try_from(offset).unwrap_or(usize::MAX))
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .collect())
    }

    async fn count_events(&self) -> Result<u64, RepositoryError> {
        Ok(self.state().events.len() as u64)
    }

    async fn insert_delivery(&self, delivery: &DeliveryAttempt) -> Result<(), RepositoryError> {
        self.state().deliveries.push(delivery.clone());
        Ok(())
    }

    async fn update_delivery(&self, delivery: &DeliveryAttempt) -> Result<(), RepositoryError> {
        let mut state = self.state();
        let existing = state
            .deliveries
            .iter_mut()
            .find(|item| item.id == delivery.id)
            .ok_or_else(|| RepositoryError::InvalidData("delivery not found".to_string()))?;
        *existing = delivery.clone();
        Ok(())
    }

    async fn list_due_deliveries(
        &self,
        now: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<DeliveryAttempt>, RepositoryError> {
        let state = self.state();
        let mut due: Vec<_> = state
            .deliveries
            .iter()
            .filter(|delivery| {
                delivery.status == DeliveryStatus::Pending
                    && delivery.next_attempt_at.is_some_and(|at| at <= now)
            })
            .cloned()
            .collect();
        due.sort_by_key(|delivery| (delivery.next_attempt_at, delivery.id));
        due.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        Ok(due)
    }

    async fn list_deliveries(
        &self,
        event_id: Option<Uuid>,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<DeliveryAttempt>, RepositoryError> {
        let state = self.state();
        let mut deliveries: Vec<_> = state
            .deliveries
            .iter()
            .filter(|delivery| event_id.is_none_or(|id| delivery.event_id == id))
            .cloned()
            .collect();
        deliveries.sort_by(|left, right| {
            right
                .created_at
                .cmp(&left.created_at)
                .then_with(|| right.id.cmp(&left.id))
        });
        Ok(deliveries
            .into_iter()
            .skip(usize::try_from(offset).unwrap_or(usize::MAX))
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .collect())
    }

    async fn count_deliveries(&self, event_id: Option<Uuid>) -> Result<u64, RepositoryError> {
        Ok(self
            .state()
            .deliveries
            .iter()
            .filter(|delivery| event_id.is_none_or(|id| delivery.event_id == id))
            .count() as u64)
    }

    async fn load_stats(&self) -> Result<NotificationStats, RepositoryError> {
        Ok(self.state().stats)
    }

    async fn add_stats(&self, delta: &NotificationStats) -> Result<(), RepositoryError> {
        self.state().stats.accumulate(delta);
        Ok(())
    }
}

struct FakeSender {
    responses: Mutex<VecDeque<Result<(), String>>>,
    calls: Mutex<Vec<(Uuid, NotificationEventKind, NotificationLanguage)>>,
}

impl FakeSender {
    fn new(responses: Vec<Result<(), String>>) -> Self {
        Self {
            responses: Mutex::new(responses.into()),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn always_ok() -> Self {
        Self::new(Vec::new())
    }
}

#[async_trait]
impl ChannelSender for FakeSender {
    async fn send(
        &self,
        channel: &NotificationChannel,
        event: &NotificationEvent,
        language: NotificationLanguage,
    ) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap()
            .push((channel.id, event.kind.clone(), language));
        self.responses.lock().unwrap().pop_front().unwrap_or(Ok(()))
    }
}

#[test]
fn retry_policy_backoff_is_bounded_and_exhausts_attempts() {
    let policy = RetryPolicy::new(3, Duration::from_secs(1), Duration::from_secs(5));
    assert!(policy.should_retry(0));
    assert!(policy.should_retry(1));
    assert!(policy.should_retry(2));
    assert!(!policy.should_retry(3));
    assert_eq!(policy.backoff(0), Duration::from_secs(1));
    assert_eq!(policy.backoff(1), Duration::from_secs(1));
    assert_eq!(policy.backoff(2), Duration::from_secs(2));
    assert_eq!(policy.backoff(3), Duration::from_secs(4));
    assert_eq!(policy.backoff(4), Duration::from_secs(5));
    assert_eq!(policy.backoff(100), Duration::from_secs(5));

    let t0 = now();
    assert_eq!(
        policy.next_attempt_at(1, t0),
        Some(t0 + chrono::Duration::seconds(1))
    );
    assert_eq!(
        policy.next_attempt_at(2, t0),
        Some(t0 + chrono::Duration::seconds(2))
    );
    assert_eq!(policy.next_attempt_at(3, t0), None);

    let zero = RetryPolicy::new(0, Duration::from_secs(1), Duration::from_secs(2));
    assert!(!zero.should_retry(1));
}

#[test]
fn circuit_breaker_opens_after_consecutive_failures_and_half_opens_after_cooldown() {
    let t0 = now();
    let mut breaker = CircuitBreaker::new(2, Duration::from_secs(10));
    assert_eq!(breaker.state(), CircuitState::Closed);
    assert!(breaker.allow(t0));

    breaker.record_failure(t0);
    assert_eq!(breaker.state(), CircuitState::Closed);
    assert_eq!(breaker.consecutive_failures(), 1);

    breaker.record_failure(t0);
    assert_eq!(breaker.state(), CircuitState::Open);
    assert_eq!(breaker.consecutive_failures(), 2);
    assert_eq!(
        breaker.opened_until(),
        Some(t0 + chrono::Duration::seconds(10))
    );
    assert!(!breaker.allow(t0 + chrono::Duration::seconds(9)));
    assert_eq!(
        breaker.retry_at(t0 + chrono::Duration::seconds(9)),
        Some(t0 + chrono::Duration::seconds(10))
    );

    let after_cooldown = t0 + chrono::Duration::seconds(10);
    assert!(breaker.allow(after_cooldown));
    assert_eq!(breaker.state(), CircuitState::HalfOpen);
    // Only one trial is allowed while half-open.
    assert!(!breaker.allow(after_cooldown));

    breaker.record_failure(after_cooldown);
    assert_eq!(breaker.state(), CircuitState::Open);
    assert_eq!(breaker.consecutive_failures(), 3);
    assert!(!breaker.allow(after_cooldown + chrono::Duration::seconds(9)));

    let second_trial = after_cooldown + chrono::Duration::seconds(10);
    assert!(breaker.allow(second_trial));
    assert_eq!(breaker.state(), CircuitState::HalfOpen);
    breaker.record_success(second_trial);
    assert_eq!(breaker.state(), CircuitState::Closed);
    assert_eq!(breaker.consecutive_failures(), 0);
    assert!(breaker.allow(second_trial));
}

#[test]
fn circuit_breaker_success_resets_failure_count() {
    let t0 = now();
    let mut breaker = CircuitBreaker::new(2, Duration::from_secs(10));
    breaker.record_failure(t0);
    breaker.record_success(t0);
    breaker.record_failure(t0);
    assert_eq!(breaker.state(), CircuitState::Closed);
    assert_eq!(breaker.consecutive_failures(), 1);
}

#[tokio::test]
async fn dispatch_applies_priority_and_subscription_filters_and_records_stats() {
    let live_subscription =
        NotificationSubscriptions::new(vec![], vec![NotificationCategory::Live]);
    let accepted = test_channel(
        "accepted",
        NotificationPriority::High,
        live_subscription.clone(),
    );
    let too_low = test_channel("too-low", NotificationPriority::Critical, live_subscription);
    let disabled = test_channel(
        "disabled",
        NotificationPriority::Low,
        NotificationSubscriptions::all_categories(),
    )
    .with_enabled(false);
    let repo = Arc::new(MemoryRepository::with_channels(vec![
        accepted.clone(),
        too_low,
        disabled,
    ]));
    let sender = Arc::new(FakeSender::always_ok());
    let service = NotificationService::with_default_config(repo.clone(), sender.clone());

    let first = service
        .publish(live_event(NotificationPriority::High), now())
        .await
        .unwrap();
    assert_eq!(first.queued, 1);
    assert_eq!(first.delivered, 1);
    assert_eq!(first.dropped, 0);
    assert_eq!(sender.calls.lock().unwrap().len(), 1);
    assert_eq!(sender.calls.lock().unwrap()[0].0, accepted.id);

    // Low priority matches neither channel's thresholds/subscriptions.
    let second = service
        .publish(live_event(NotificationPriority::Low), now())
        .await
        .unwrap();
    assert_eq!(second.queued, 0);
    assert_eq!(second.dropped, 1);
    assert_eq!(service.stats().await.unwrap().queued, 2);
    assert_eq!(service.stats().await.unwrap().delivered, 1);
    assert_eq!(service.stats().await.unwrap().dropped, 1);
    assert_eq!(repo.state().events.len(), 2);
    assert_eq!(repo.state().deliveries.len(), 1);
}

#[tokio::test]
async fn test_channel_ignores_min_priority_and_subscriptions_but_rejects_disabled() {
    let channel = test_channel(
        "strict",
        NotificationPriority::Critical,
        NotificationSubscriptions::default(),
    )
    .with_language(insight_domain::notification::ChannelLanguage::ZhCn);
    let repo = Arc::new(MemoryRepository::with_channels(vec![channel.clone()]));
    let sender = Arc::new(FakeSender::always_ok());
    let service = NotificationService::with_default_config(repo.clone(), sender.clone());

    let attempt = service.test_channel(channel.id, now()).await.unwrap();
    assert_eq!(attempt.status, DeliveryStatus::Delivered);
    assert_eq!(attempt.attempts, 1);
    {
        let calls = sender.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].1, NotificationEventKind::Test);
        assert_eq!(calls[0].2, NotificationLanguage::ZhCn);
    }
    let events = repo.state().events.clone();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].priority, NotificationPriority::Normal);

    let disabled = channel.clone().with_enabled(false);
    service
        .upsert_channel(&disabled)
        .await
        .expect("upsert disabled channel");
    let error = service.test_channel(channel.id, now()).await.unwrap_err();
    assert!(matches!(error, NotificationError::ChannelDisabled));
    assert_eq!(repo.state().events.len(), 1);

    let missing = service
        .test_channel(Uuid::now_v7(), now())
        .await
        .unwrap_err();
    assert!(matches!(missing, NotificationError::ChannelNotFound));
}

#[tokio::test]
async fn retries_backoff_and_circuit_breaker_defer_and_recover_deliveries() {
    let subscription = NotificationSubscriptions::new(vec![], vec![NotificationCategory::Live]);
    let channel = test_channel("flaky", NotificationPriority::Normal, subscription.clone());
    let repo = Arc::new(MemoryRepository::with_channels(vec![channel.clone()]));
    let sender = Arc::new(FakeSender::new(vec![
        Err("first failure\nwith newline".to_string()),
        Err("second failure".to_string()),
        Ok(()),
    ]));
    let config = NotificationDispatchConfig {
        retry: RetryPolicy::new(2, Duration::from_secs(10), Duration::from_secs(60)),
        circuit_failure_threshold: 2,
        circuit_cooldown: Duration::from_secs(30),
        server_language: NotificationLanguage::En,
    };
    let service = NotificationService::new(repo.clone(), sender.clone(), config);
    let t0 = now();

    let first = service
        .publish(live_event(NotificationPriority::Normal), t0)
        .await
        .unwrap();
    assert_eq!(first.queued, 1);
    assert_eq!(first.retrying, 1);
    assert_eq!(first.delivered, 0);
    assert_eq!(first.failed, 0);
    let delivery = repo.state().deliveries[0].clone();
    assert_eq!(delivery.status, DeliveryStatus::Pending);
    assert_eq!(delivery.attempts, 1);
    assert_eq!(
        delivery.next_attempt_at,
        Some(t0 + chrono::Duration::seconds(10))
    );
    assert_eq!(
        delivery.last_error.as_deref(),
        Some("first failure with newline")
    );
    assert_eq!(service.circuit_state(channel.id), CircuitState::Closed);

    // Not due yet.
    let none = service
        .dispatch_pending(t0 + chrono::Duration::seconds(5), 10)
        .await
        .unwrap();
    assert_eq!(none, DispatchSummary::default());

    // Second attempt exhausts retries and opens the circuit (threshold 2).
    let second = service
        .dispatch_pending(t0 + chrono::Duration::seconds(10), 10)
        .await
        .unwrap();
    assert_eq!(second.failed, 1);
    assert_eq!(service.stats().await.unwrap().failed, 1);
    assert_eq!(service.circuit_state(channel.id), CircuitState::Open);
    let delivery = repo.state().deliveries[0].clone();
    assert_eq!(delivery.status, DeliveryStatus::Failed);
    assert_eq!(delivery.attempts, 2);
    assert_eq!(delivery.next_attempt_at, None);

    // A new event while the circuit is open is deferred without using attempts.
    let t10 = t0 + chrono::Duration::seconds(10);
    let deferred = service
        .publish(live_event(NotificationPriority::Normal), t10)
        .await
        .unwrap();
    assert_eq!(deferred.retrying, 1);
    assert_eq!(deferred.failed, 0);
    let deferred_delivery = repo
        .state()
        .deliveries
        .iter()
        .find(|item| item.created_at == t10)
        .cloned()
        .expect("deferred delivery exists");
    assert_eq!(deferred_delivery.status, DeliveryStatus::Pending);
    assert_eq!(deferred_delivery.attempts, 0);
    assert_eq!(
        deferred_delivery.next_attempt_at,
        Some(t10 + chrono::Duration::seconds(30))
    );

    // After cooldown the circuit half-opens and the delivery succeeds.
    let t40 = t10 + chrono::Duration::seconds(30);
    let recovered = service.dispatch_pending(t40, 10).await.unwrap();
    assert_eq!(recovered.delivered, 1);
    assert_eq!(service.circuit_state(channel.id), CircuitState::Closed);
    assert_eq!(service.stats().await.unwrap().delivered, 1);
    assert_eq!(service.stats().await.unwrap().failed, 1);
}

#[tokio::test]
async fn disabled_channel_is_dropped_before_dispatch() {
    let channel = test_channel(
        "will-disable",
        NotificationPriority::Normal,
        NotificationSubscriptions::all_categories(),
    );
    let repo = Arc::new(MemoryRepository::with_channels(vec![channel.clone()]));
    let sender = Arc::new(FakeSender::always_ok());
    let service = NotificationService::with_default_config(repo.clone(), sender);
    service
        .enqueue(&live_event(NotificationPriority::Normal), now())
        .await
        .unwrap();
    let disabled = channel.with_enabled(false);
    service.upsert_channel(&disabled).await.unwrap();

    let summary = service.dispatch_pending(now(), 10).await.unwrap();
    assert_eq!(summary.dropped, 1);
    let delivery = repo.state().deliveries[0].clone();
    assert_eq!(delivery.status, DeliveryStatus::Dropped);
    assert_eq!(delivery.attempts, 0);
    assert_eq!(service.stats().await.unwrap().dropped, 1);
}

#[tokio::test]
async fn channel_kind_mismatch_is_rejected() {
    let channel = test_channel(
        "mismatch",
        NotificationPriority::Normal,
        NotificationSubscriptions::all_categories(),
    );
    let repo = Arc::new(MemoryRepository::default());
    let sender = Arc::new(FakeSender::always_ok());
    let service = NotificationService::with_default_config(repo, sender);
    let mut broken = channel;
    broken.kind = insight_domain::notification::NotificationChannelKind::Feishu;
    let error = service.upsert_channel(&broken).await.unwrap_err();
    assert!(matches!(error, NotificationError::InvalidChannel(_)));
}
