use insight_domain::danmaku::DanmakuMessage;
use insight_domain::ports::{DanmakuReadRepository, RepositoryError};
use uuid::Uuid;

const PAGE_SIZE: u32 = 500;

pub(crate) async fn load_all_messages(
    repository: &dyn DanmakuReadRepository,
    room_id: Uuid,
    live_session_id: Option<Uuid>,
) -> Result<Vec<DanmakuMessage>, RepositoryError> {
    let total = repository.count_messages(room_id, live_session_id).await?;
    if total == 0 {
        return Ok(Vec::new());
    }
    let initial_capacity = usize::try_from(total.min(100_000)).unwrap_or(0);
    let mut messages = Vec::with_capacity(initial_capacity);
    let mut offset = 0u64;
    loop {
        let page = repository
            .list_messages(room_id, live_session_id, PAGE_SIZE, offset)
            .await?;
        let page_len = page.len();
        messages.extend(page);
        offset = offset.saturating_add(page_len as u64);
        if page_len < PAGE_SIZE as usize {
            break;
        }
    }
    Ok(messages)
}
