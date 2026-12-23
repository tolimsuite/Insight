//! Douyin live-room WebSocket danmaku source.

use std::collections::VecDeque;
use std::io::Read;
use std::sync::Once;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use flate2::read::GzDecoder;
use futures_util::{SinkExt, StreamExt};
use insight_application::danmaku::{DanmakuError, DanmakuSource, DanmakuStream, NewDanmaku};
use insight_domain::platform::Platform;
use insight_domain::room::MonitorRoom;
use md5::{Digest as _, Md5};
use tokio::time::{Duration, Interval, MissedTickBehavior, interval};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};
use uuid::Uuid;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36";
const BROWSER_VERSION_QUERY: &str = "5.0%20(Windows%20NT%2010.0;%20Win64;%20x64)%20AppleWebKit/537.36%20(KHTML,%20like%20Gecko)%20Chrome/126.0.0.0%20Safari/537.36";
const WEBCAST_SDK_VERSION: &str = "1.0.15";
const USER_UNIQUE_ID: &str = "7319483754668557238";
const WRDS_VERSION: &str = "7392094459690748497";
const WS_BASE: &str = "wss://webcast100-ws-web-lq.douyin.com/webcast/im/push/v2/";
const HEARTBEAT_FRAME: [u8; 4] = [0x3a, 0x02, b'h', b'b'];
const ALPHABET: &[u8; 64] = b"Dkdpgh4ZKsQB80/Mfvw36XI1R25+WUAlEi7NLboqYTOPuzmFjJnryx9HVGcaStCe";

/// WebSocket danmaku connector using a public live page to resolve the room id.
#[derive(Clone)]
pub struct DouyinDanmakuSource {
    http: reqwest::Client,
    base_url: reqwest::Url,
    cookie: Option<String>,
    signer: std::sync::Arc<WebcastSigner>,
}

struct WebcastSigner {
    counter: AtomicU8,
}

impl WebcastSigner {
    fn new() -> Self {
        Self {
            counter: AtomicU8::new(0),
        }
    }

    fn sign(&self, stub: &str) -> Result<String, String> {
        let random = Uuid::new_v4().into_bytes();
        let counter = self.counter.fetch_add(1, Ordering::Relaxed).wrapping_add(1) & 0x3f;
        sign_with_values(
            stub,
            counter,
            random[0] & 1 == 1,
            random[1] % 255,
            random[2] % 255,
        )
    }
}

impl DouyinDanmakuSource {
    /// Create a source with its own platform-scoped HTTP client.
    pub fn new(http: reqwest::Client, base_url: reqwest::Url, cookie: Option<String>) -> Self {
        Self {
            http,
            base_url,
            cookie,
            signer: std::sync::Arc::new(WebcastSigner::new()),
        }
    }

    async fn load_page_context(&self, web_rid: &str) -> Result<(String, String), DanmakuError> {
        let mut page_url = self.base_url.clone();
        page_url
            .path_segments_mut()
            .map_err(|()| DanmakuError::Source("invalid Douyin base URL".to_string()))?
            .pop_if_empty()
            .push(web_rid);
        let mut request = self
            .http
            .get(page_url)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .header(reqwest::header::ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9");
        if let Some(cookie) = &self.cookie {
            request = request.header(reqwest::header::COOKIE, cookie);
        }
        let response = request
            .send()
            .await
            .map_err(|error| DanmakuError::Source(error.to_string()))?;
        if !response.status().is_success() {
            return Err(DanmakuError::Source(format!(
                "Douyin live page returned HTTP {}",
                response.status()
            )));
        }
        let anonymous_cookie = response
            .headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .filter_map(|value| value.split(';').next())
            .map(str::trim)
            .filter(|pair| pair.contains('='))
            .collect::<Vec<_>>()
            .join("; ");
        let html = response
            .text()
            .await
            .map_err(|error| DanmakuError::Source(error.to_string()))?;
        let room_id = extract_room_id(&html).ok_or_else(|| {
            DanmakuError::Source("room id was not found in the live page".to_string())
        })?;
        let cookie = self.cookie.clone().unwrap_or(anonymous_cookie);
        if cookie.trim().is_empty() {
            return Err(DanmakuError::Source(
                "anonymous live page cookie was missing".to_string(),
            ));
        }
        Ok((room_id, cookie))
    }
}

#[async_trait]
impl DanmakuSource for DouyinDanmakuSource {
    async fn connect(&self, room: &MonitorRoom) -> Result<Box<dyn DanmakuStream>, DanmakuError> {
        if room.platform != Platform::Douyin {
            return Err(DanmakuError::Source(format!(
                "unsupported platform: {}",
                room.platform
            )));
        }
        let (room_id, cookie) = self.load_page_context(&room.platform_room_id).await?;
        let stub = websocket_md5_stub(&room_id, USER_UNIQUE_ID);
        let signature = self.signer.sign(&stub).map_err(DanmakuError::Source)?;
        let url = websocket_url(&room_id, USER_UNIQUE_ID, &signature);
        static INSTALL_PROVIDER: Once = Once::new();
        INSTALL_PROVIDER.call_once(|| {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        });
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(|error| DanmakuError::Source(error.to_string()))?;
        request.headers_mut().insert(
            "cookie",
            HeaderValue::from_str(&cookie)
                .map_err(|error| DanmakuError::Source(format!("invalid cookie header: {error}")))?,
        );
        request
            .headers_mut()
            .insert("user-agent", HeaderValue::from_static(USER_AGENT));
        request.headers_mut().insert(
            "origin",
            HeaderValue::from_static("https://live.douyin.com"),
        );
        let (websocket, _) = connect_async(request)
            .await
            .map_err(|error| DanmakuError::Source(error.to_string()))?;
        let mut heartbeat = interval(Duration::from_secs(10));
        heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        Ok(Box::new(DouyinDanmakuStream {
            websocket,
            heartbeat,
            pending: VecDeque::new(),
        }))
    }
}

struct DouyinDanmakuStream {
    websocket: WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>,
    heartbeat: Interval,
    pending: VecDeque<NewDanmaku>,
}

#[async_trait]
impl DanmakuStream for DouyinDanmakuStream {
    async fn next(&mut self) -> Result<Option<NewDanmaku>, DanmakuError> {
        if let Some(message) = self.pending.pop_front() {
            return Ok(Some(message));
        }
        loop {
            tokio::select! {
                _ = self.heartbeat.tick() => {
                    self.websocket
                        .send(Message::Ping(HEARTBEAT_FRAME.to_vec().into()))
                        .await
                        .map_err(|error| DanmakuError::Source(error.to_string()))?;
                }
                message = self.websocket.next() => {
                    match message {
                        Some(Ok(Message::Binary(bytes))) => {
                            let now = chrono::Utc::now();
                            let decoded = decode_message_frame(&bytes, now)
                                .map_err(DanmakuError::Source)?;
                            if let Some(ack) = decoded.ack {
                                self.websocket
                                    .send(Message::Binary(ack.into()))
                                    .await
                                    .map_err(|error| DanmakuError::Source(error.to_string()))?;
                            }
                            self.pending.extend(decoded.messages);
                            if let Some(message) = self.pending.pop_front() {
                                return Ok(Some(message));
                            }
                        }
                        Some(Ok(Message::Ping(payload))) => {
                            self.websocket
                                .send(Message::Pong(payload))
                                .await
                                .map_err(|error| DanmakuError::Source(error.to_string()))?;
                        }
                        Some(Ok(Message::Close(_))) | None => return Ok(None),
                        Some(Ok(_)) => {}
                        Some(Err(error)) => return Err(DanmakuError::Source(error.to_string())),
                    }
                }
            }
        }
    }
}

fn extract_room_id(html: &str) -> Option<String> {
    for marker in ["roomId\\\":\\\"", "\"roomId\":\""] {
        let mut offset = 0;
        while let Some(found) = html[offset..].find(marker) {
            let start = offset + found + marker.len();
            let rest = &html[start..];
            let length = rest
                .char_indices()
                .take_while(|(_, character)| character.is_ascii_digit())
                .last()
                .map_or(0, |(index, character)| index + character.len_utf8());
            if length > 0 {
                return Some(rest[..length].to_string());
            }
            offset = start;
        }
    }
    None
}

fn websocket_md5_stub(room_id: &str, user_unique_id: &str) -> String {
    let input = format!(
        "live_id=1,aid=6383,version_code=180800,webcast_sdk_version={WEBCAST_SDK_VERSION},room_id={room_id},sub_room_id=,sub_channel_id=,did_rule=3,user_unique_id={user_unique_id},device_platform=web,device_type=,ac=,identity=audience"
    );
    hex_lower(&Md5::digest(input.as_bytes()))
}

fn websocket_url(room_id: &str, user_unique_id: &str, signature: &str) -> String {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis())
        .unwrap_or(0);
    let internal_ext = format!(
        "internal_src:dim|wss_push_room_id:{room_id}|wss_push_did:{user_unique_id}|first_req_ms:{now_ms}|fetch_time:{now_ms}|seq:1|wss_info:0-{now_ms}-0-0|wrds_v:{WRDS_VERSION}"
    );
    format!(
        "{WS_BASE}?app_name=douyin_web&version_code=180800&webcast_sdk_version={WEBCAST_SDK_VERSION}&update_version_code={WEBCAST_SDK_VERSION}&compress=gzip&device_platform=web&cookie_enabled=true&screen_width=1536&screen_height=864&browser_language=zh-CN&browser_platform=Win32&browser_name=Mozilla&browser_version={BROWSER_VERSION_QUERY}&browser_online=true&tz_name=Asia/Shanghai&cursor=d-1_u-1_fh-7392091211001140287_t-1721106114633_r-1&internal_ext={internal_ext}&host=https://live.douyin.com&aid=6383&live_id=1&did_rule=3&endpoint=live_pc&support_wrds=1&user_unique_id={user_unique_id}&im_path=/webcast/im/fetch/&identity=audience&need_persist_msg_count=15&insert_task_id=&live_reason=&room_id={room_id}&heartbeatDuration=0&signature={signature}"
    )
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

fn sign_with_values(
    stub: &str,
    counter: u8,
    random_flag: bool,
    payload_random: u8,
    key_random: u8,
) -> Result<String, String> {
    let stub_bytes = hex_decode(stub)
        .ok_or_else(|| "X-MS-STUB must be a 32-character MD5 hex string".to_string())?;
    if stub_bytes.len() != 16 {
        return Err("X-MS-STUB must be a 32-character MD5 hex string".to_string());
    }
    let stub_digest = Md5::digest(&stub_bytes);
    let empty_first = Md5::digest(b"");
    let empty_digest = Md5::digest(empty_first);
    let mut payload = [0_u8; 10];
    payload[0] = counter & 0x3f;
    payload[1] = 0;
    payload[2] = 1;
    payload[3] = 14;
    payload[4] = empty_digest[14];
    payload[5] = empty_digest[15];
    payload[6] = stub_digest[14];
    payload[7] = stub_digest[15];
    payload[8] = payload_random;
    for index in 0..9 {
        payload[9] ^= payload[index];
    }
    let encrypted = rc4(&[key_random], &payload);
    let mut bytes = Vec::with_capacity(12);
    bytes.push(0x40 | if random_flag { 0x10 } else { 0 });
    bytes.push(key_random);
    bytes.extend_from_slice(&encrypted);
    Ok(custom_base64(&bytes))
}

fn hex_decode(value: &str) -> Option<Vec<u8>> {
    if !value.len().is_multiple_of(2) {
        return None;
    }
    (0..value.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&value[index..index + 2], 16).ok())
        .collect()
}

fn rc4(key: &[u8], input: &[u8]) -> Vec<u8> {
    let mut state = [0_u8; 256];
    for (index, byte) in state.iter_mut().enumerate() {
        *byte = index as u8;
    }
    let mut j = 0_usize;
    for i in 0..256 {
        j = (j + usize::from(state[i]) + usize::from(key[i % key.len()])) % 256;
        state.swap(i, j);
    }
    let mut i = 0_usize;
    j = 0;
    let mut out = Vec::with_capacity(input.len());
    for byte in input {
        i = (i + 1) % 256;
        j = (j + usize::from(state[i])) % 256;
        state.swap(i, j);
        let index = (usize::from(state[i]) + usize::from(state[j])) % 256;
        out.push(byte ^ state[index]);
    }
    out
}

fn custom_base64(input: &[u8]) -> String {
    if !input.len().is_multiple_of(3) {
        return String::new();
    }
    let mut output = String::with_capacity(input.len() / 3 * 4);
    for chunk in input.as_chunks::<3>().0 {
        let value = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        output.push(ALPHABET[((value >> 18) & 0x3f) as usize] as char);
        output.push(ALPHABET[((value >> 12) & 0x3f) as usize] as char);
        output.push(ALPHABET[((value >> 6) & 0x3f) as usize] as char);
        output.push(ALPHABET[(value & 0x3f) as usize] as char);
    }
    output
}

struct DecodedFrame {
    messages: Vec<NewDanmaku>,
    ack: Option<Vec<u8>>,
}

fn decode_message_frame(
    data: &[u8],
    received_at: chrono::DateTime<chrono::Utc>,
) -> Result<DecodedFrame, String> {
    let frame = decode_push_frame(data).ok_or_else(|| "invalid PushFrame".to_string())?;
    if frame.payload.is_empty() {
        return Ok(DecodedFrame {
            messages: Vec::new(),
            ack: None,
        });
    }
    let decompressed = decompress(&frame.payload)?;
    let response = decode_response(&decompressed).ok_or_else(|| "invalid Response".to_string())?;
    let mut messages = Vec::new();
    for message in response.messages {
        if message.method == "WebcastChatMessage"
            && let Some(chat) = decode_chat(&message.payload)
        {
            messages.push(NewDanmaku {
                platform_message_id: message.msg_id,
                username: chat.username,
                content: chat.content,
                received_at,
            });
        }
    }
    let ack = response
        .need_ack
        .then(|| encode_ack(frame.log_id, &response.internal_ext));
    Ok(DecodedFrame { messages, ack })
}

fn decompress(payload: &[u8]) -> Result<Vec<u8>, String> {
    if payload.starts_with(&[0x1f, 0x8b]) {
        let mut output = Vec::new();
        GzDecoder::new(payload)
            .read_to_end(&mut output)
            .map_err(|error| error.to_string())?;
        Ok(output)
    } else {
        Ok(payload.to_vec())
    }
}

struct PushFrame {
    log_id: u64,
    payload: Vec<u8>,
}

struct ProtoReader<'a> {
    data: &'a [u8],
    position: usize,
}

enum ProtoValue<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

impl<'a> ProtoReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    fn varint(&mut self) -> Option<u64> {
        let mut result = 0_u64;
        for shift in (0..70).step_by(7) {
            let byte = *self.data.get(self.position)?;
            self.position += 1;
            result |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(result);
            }
        }
        None
    }

    fn next_field(&mut self) -> Option<(u32, ProtoValue<'a>)> {
        if self.position >= self.data.len() {
            return None;
        }
        let key = self.varint()?;
        let number = u32::try_from(key >> 3).ok()?;
        let wire = (key & 7) as u8;
        match wire {
            0 => Some((number, ProtoValue::Varint(self.varint()?))),
            1 => {
                self.position = self.position.checked_add(8)?;
                (self.position <= self.data.len()).then_some((number, ProtoValue::Fixed))
            }
            2 => {
                let length = usize::try_from(self.varint()?).ok()?;
                let end = self.position.checked_add(length)?;
                let value = self.data.get(self.position..end)?;
                self.position = end;
                Some((number, ProtoValue::Bytes(value)))
            }
            5 => {
                self.position = self.position.checked_add(4)?;
                (self.position <= self.data.len()).then_some((number, ProtoValue::Fixed))
            }
            _ => None,
        }
    }
}

fn decode_push_frame(data: &[u8]) -> Option<PushFrame> {
    let mut reader = ProtoReader::new(data);
    let mut frame = PushFrame {
        log_id: 0,
        payload: Vec::new(),
    };
    while let Some((number, value)) = reader.next_field() {
        match (number, value) {
            (2, ProtoValue::Varint(log_id)) => frame.log_id = log_id,
            (8, ProtoValue::Bytes(payload)) => frame.payload = payload.to_vec(),
            _ => {}
        }
    }
    Some(frame)
}

struct DecodedResponse {
    messages: Vec<DecodedMessage>,
    internal_ext: String,
    need_ack: bool,
}

struct DecodedMessage {
    method: String,
    payload: Vec<u8>,
    msg_id: Option<String>,
}

fn decode_response(data: &[u8]) -> Option<DecodedResponse> {
    let mut reader = ProtoReader::new(data);
    let mut output = DecodedResponse {
        messages: Vec::new(),
        internal_ext: String::new(),
        need_ack: false,
    };
    while let Some((number, value)) = reader.next_field() {
        match (number, value) {
            (1, ProtoValue::Bytes(bytes)) => {
                if let Some(message) = decode_message(bytes) {
                    output.messages.push(message);
                }
            }
            (5, ProtoValue::Bytes(bytes)) => {
                output.internal_ext = String::from_utf8_lossy(bytes).into_owned()
            }
            (9, ProtoValue::Varint(flag)) => output.need_ack = flag != 0,
            _ => {}
        }
    }
    Some(output)
}

fn decode_message(data: &[u8]) -> Option<DecodedMessage> {
    let mut reader = ProtoReader::new(data);
    let mut method = String::new();
    let mut payload = Vec::new();
    let mut msg_id = None;
    while let Some((number, value)) = reader.next_field() {
        match (number, value) {
            (1, ProtoValue::Bytes(bytes)) => method = String::from_utf8_lossy(bytes).into_owned(),
            (2, ProtoValue::Bytes(bytes)) => payload = bytes.to_vec(),
            (3, ProtoValue::Varint(value)) => msg_id = Some(value.to_string()),
            _ => {}
        }
    }
    Some(DecodedMessage {
        method,
        payload,
        msg_id,
    })
}

struct DecodedChat {
    username: Option<String>,
    content: String,
}

fn decode_chat(data: &[u8]) -> Option<DecodedChat> {
    let mut reader = ProtoReader::new(data);
    let mut username = None;
    let mut content = None;
    while let Some((number, value)) = reader.next_field() {
        match (number, value) {
            (2, ProtoValue::Bytes(bytes)) => username = decode_user_name(bytes),
            (3, ProtoValue::Bytes(bytes)) => {
                content = Some(String::from_utf8_lossy(bytes).into_owned())
            }
            _ => {}
        }
    }
    let content = content?;
    Some(DecodedChat { username, content })
}

fn decode_user_name(data: &[u8]) -> Option<String> {
    let mut reader = ProtoReader::new(data);
    while let Some((number, value)) = reader.next_field() {
        if number == 3
            && let ProtoValue::Bytes(bytes) = value
        {
            let name = String::from_utf8_lossy(bytes).into_owned();
            if !name.trim().is_empty() {
                return Some(name);
            }
        }
    }
    None
}

fn encode_varint(mut value: u64, output: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            output.push(byte);
            break;
        }
        output.push(byte | 0x80);
    }
}

fn encode_ack(log_id: u64, internal_ext: &str) -> Vec<u8> {
    let mut output = Vec::new();
    output.push(0x10);
    encode_varint(log_id, &mut output);
    output.push(0x3a);
    output.push(3);
    output.extend_from_slice(b"ack");
    output.push(0x42);
    encode_varint(internal_ext.len() as u64, &mut output);
    output.extend_from_slice(internal_ext.as_bytes());
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_known_md5_stub() {
        assert_eq!(
            websocket_md5_stub("7659772534023654196", "7659776308930922010"),
            "94d8b625e851f0a1f70db875514e621c"
        );
    }

    #[test]
    fn matches_reference_signature_vectors() {
        let stub = "704f436b2558b0d7a1c7e758527dd8f1";
        assert_eq!(
            sign_with_values(stub, 1, true, 63, 63).unwrap(),
            "6pt0VC0aRZDP7n07"
        );
        assert_eq!(
            sign_with_values(stub, 0, false, 0, 6).unwrap(),
            "fD+evFuzasjOC8Uu"
        );
    }

    #[test]
    fn extracts_room_id_from_escaped_page_data() {
        let html =
            "roomId\\\":\\\"$undefined\\\", later roomId\\\":\\\"7722039442500078336\\\", next";
        assert_eq!(
            extract_room_id(html).as_deref(),
            Some("7722039442500078336")
        );
    }
}
