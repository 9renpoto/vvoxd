use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio::time::Instant;
use vvoxd::queue::{QueueError, SynthesisQueue};
use vvoxd::voicevox::{VoiceInfo, VoicevoxClient, VoicevoxError};

#[derive(Debug, Clone)]
struct RecordedRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    body: Vec<u8>,
}

struct MockResponse {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
    delay: Duration,
}

impl MockResponse {
    fn json(status: u16, body: &str) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: body.as_bytes().to_vec(),
            delay: Duration::ZERO,
        }
    }

    fn wav(body: Vec<u8>) -> Self {
        Self {
            status: 200,
            content_type: "audio/wav",
            body,
            delay: Duration::ZERO,
        }
    }

    fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

fn decode_query_component(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("00");
                let val = u8::from_str_radix(hex, 16).unwrap_or(0);
                out.push(val);
                i += 3;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(raw: &str) -> HashMap<String, String> {
    if raw.is_empty() {
        return HashMap::new();
    }
    raw.split('&')
        .filter_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            Some((decode_query_component(k), decode_query_component(v)))
        })
        .collect()
}

async fn read_http_request(stream: &mut TcpStream) -> Option<RecordedRequest> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next()?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?;
    let (path, raw_query) = target.split_once('?').unwrap_or((target, ""));

    let mut content_length = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':')
            && k.trim().eq_ignore_ascii_case("content-length")
        {
            content_length = v.trim().parse().unwrap_or(0);
        }
    }

    let body_start = header_end + 4;
    while buf.len() < body_start + content_length {
        let n = stream.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = buf[body_start..(body_start + content_length).min(buf.len())].to_vec();

    Some(RecordedRequest {
        method,
        path: path.to_string(),
        query: parse_query(raw_query),
        body,
    })
}

async fn spawn_mock_server<F, Fut>(handler: F) -> (String, tokio::task::JoinHandle<()>)
where
    F: Fn(RecordedRequest) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = MockResponse> + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handler = Arc::new(handler);

    let task = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                let Some(req) = read_http_request(&mut stream).await else {
                    return;
                };
                let resp = handler(req).await;
                if !resp.delay.is_zero() {
                    tokio::time::sleep(resp.delay).await;
                }
                let reason = match resp.status {
                    200 => "OK",
                    400 => "Bad Request",
                    404 => "Not Found",
                    503 => "Service Unavailable",
                    _ => "Status",
                };
                let header = format!(
                    "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    resp.status,
                    reason,
                    resp.content_type,
                    resp.body.len()
                );
                let _ = stream.write_all(header.as_bytes()).await;
                let _ = stream.write_all(&resp.body).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    (format!("http://{addr}"), task)
}

#[tokio::test]
async fn list_voices_flattens_speakers_payload() {
    let (base_url, handle) = spawn_mock_server(|req| async move {
        assert_eq!(req.method, "GET");
        assert_eq!(req.path, "/speakers");
        MockResponse::json(
            200,
            r#"[
              {
                "name": "Voice A",
                "speaker_uuid": "uuid-a",
                "styles": [
                  { "name": "Normal", "id": 3, "type": "talk" },
                  { "name": "Whisper", "id": 22 }
                ]
              }
            ]"#,
        )
    })
    .await;

    let client = VoicevoxClient::new(base_url, Duration::from_secs(2), 0, Duration::ZERO).unwrap();
    let voices = client.list_voices().await.unwrap();
    assert_eq!(
        voices,
        vec![
            VoiceInfo {
                id: 3,
                speaker: "Voice A".to_string(),
                style: "Normal".to_string(),
                name: "Voice A (Normal)".to_string(),
                speaker_uuid: "uuid-a".to_string(),
                style_type: Some("talk".to_string()),
            },
            VoiceInfo {
                id: 22,
                speaker: "Voice A".to_string(),
                style: "Whisper".to_string(),
                name: "Voice A (Whisper)".to_string(),
                speaker_uuid: "uuid-a".to_string(),
                style_type: None,
            },
        ]
    );

    handle.abort();
}

#[tokio::test]
async fn synthesize_chunk_retries_503_and_overrides_speed_scale() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let recorded_body = Arc::new(Mutex::new(None));

    let attempts_clone = Arc::clone(&attempts);
    let body_clone = Arc::clone(&recorded_body);
    let (base_url, handle) = spawn_mock_server(move |req| {
        let attempts = Arc::clone(&attempts_clone);
        let body_slot = Arc::clone(&body_clone);
        async move {
            match req.path.as_str() {
                "/audio_query" => {
                    let n = attempts.fetch_add(1, Ordering::SeqCst) + 1;
                    if n <= 2 {
                        return MockResponse::json(503, "busy");
                    }
                    assert_eq!(
                        req.query.get("text").map(String::as_str),
                        Some("こんにちは")
                    );
                    assert_eq!(req.query.get("speaker").map(String::as_str), Some("3"));
                    MockResponse::json(200, r#"{"speedScale":1.0,"accent_phrases":[]}"#)
                }
                "/synthesis" => {
                    assert_eq!(req.query.get("speaker").map(String::as_str), Some("3"));
                    *body_slot.lock().await =
                        Some(serde_json::from_slice::<serde_json::Value>(&req.body).unwrap());
                    MockResponse::wav(b"RIFFWAVE".to_vec())
                }
                _ => MockResponse::json(404, "not found"),
            }
        }
    })
    .await;

    let client = VoicevoxClient::new(
        base_url,
        Duration::from_secs(2),
        2,
        Duration::from_millis(5),
    )
    .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let wav = client
        .synthesize_chunk("こんにちは", 3, 1.25, deadline)
        .await
        .unwrap();

    assert_eq!(wav, b"RIFFWAVE");
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
    let sent = recorded_body.lock().await.clone().unwrap();
    assert_eq!(sent["speedScale"].as_f64(), Some(1.25));

    handle.abort();
}

#[tokio::test]
async fn synthesize_chunk_fails_fast_on_4xx_without_retry() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_clone = Arc::clone(&attempts);
    let (base_url, handle) = spawn_mock_server(move |_| {
        let attempts = Arc::clone(&attempts_clone);
        async move {
            attempts.fetch_add(1, Ordering::SeqCst);
            MockResponse::json(400, "bad speaker")
        }
    })
    .await;

    let client = VoicevoxClient::new(
        base_url,
        Duration::from_secs(2),
        2,
        Duration::from_millis(5),
    )
    .unwrap();
    let err = client
        .synthesize_chunk("bad", 99, 1.0, Instant::now() + Duration::from_secs(2))
        .await
        .unwrap_err();

    assert!(matches!(
        err,
        VoicevoxError::UpstreamStatus { status: 400, .. }
    ));
    assert_eq!(attempts.load(Ordering::SeqCst), 1);

    handle.abort();
}

#[tokio::test]
async fn synthesize_chunk_times_out_against_request_deadline() {
    let (base_url, handle) = spawn_mock_server(|_| async {
        MockResponse::json(200, r#"{"speedScale":1.0}"#).with_delay(Duration::from_millis(300))
    })
    .await;

    let client = VoicevoxClient::new(
        base_url,
        Duration::from_secs(5),
        2,
        Duration::from_millis(5),
    )
    .unwrap();
    let err = client
        .synthesize_chunk("slow", 3, 1.0, Instant::now() + Duration::from_millis(60))
        .await
        .unwrap_err();

    assert_eq!(err, VoicevoxError::Timeout);

    handle.abort();
}

#[tokio::test]
async fn queue_serializes_bounds_depth_times_out_and_releases_on_drop() {
    let queue = Arc::new(SynthesisQueue::new(1));
    let active = Arc::new(AtomicUsize::new(0));
    let max_active = Arc::new(AtomicUsize::new(0));

    // Hold active slot and fill the single waiting slot.
    let p1 = queue
        .acquire_until(Instant::now() + Duration::from_secs(2))
        .await
        .unwrap();

    let q_waiter = Arc::clone(&queue);
    let active_clone = Arc::clone(&active);
    let max_clone = Arc::clone(&max_active);
    let waiter = tokio::spawn(async move {
        let _permit = q_waiter
            .acquire_until(Instant::now() + Duration::from_secs(2))
            .await
            .unwrap();
        let cur = active_clone.fetch_add(1, Ordering::SeqCst) + 1;
        max_clone.fetch_max(cur, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(20)).await;
        active_clone.fetch_sub(1, Ordering::SeqCst);
    });

    // Give the spawned waiter a moment to enter the queue.
    tokio::time::sleep(Duration::from_millis(20)).await;

    // Third caller exceeds active(1) + max_queue_depth(1) -> Full.
    let full_err = queue
        .acquire_until(Instant::now() + Duration::from_millis(100))
        .await
        .err();
    assert_eq!(full_err, Some(QueueError::Full));

    // Dropping the active permit lets the waiter run cleanly.
    drop(p1);
    waiter.await.unwrap();
    assert_eq!(max_active.load(Ordering::SeqCst), 1);

    // Timeout while waiting releases slot immediately for the next caller.
    let p_hold = queue
        .acquire_until(Instant::now() + Duration::from_secs(2))
        .await
        .unwrap();
    let timeout_err = queue
        .acquire_until(Instant::now() + Duration::from_millis(40))
        .await
        .err();
    assert_eq!(timeout_err, Some(QueueError::Timeout));
    drop(p_hold);

    // Slot is reusable right after timeout + release.
    let _p_next = queue
        .acquire_until(Instant::now() + Duration::from_millis(100))
        .await
        .unwrap();
}

#[tokio::test]
async fn queue_rejects_already_expired_deadline_when_idle() {
    let queue = SynthesisQueue::new(1);
    let expired = Instant::now() - Duration::from_millis(1);
    assert_eq!(
        queue.acquire_until(expired).await.err(),
        Some(QueueError::Timeout)
    );

    // Slot must remain completely free and usable.
    let _permit = queue
        .acquire_until(Instant::now() + Duration::from_millis(100))
        .await
        .unwrap();
}

#[tokio::test]
async fn synthesize_chunk_retries_truncated_json_body_and_fails_fast_on_malformed_json() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_clone = Arc::clone(&attempts);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let attempts = Arc::clone(&attempts_clone);
            tokio::spawn(async move {
                let Some(req) = read_http_request(&mut stream).await else {
                    return;
                };
                match req.path.as_str() {
                    "/audio_query" => {
                        let n = attempts.fetch_add(1, Ordering::SeqCst) + 1;
                        if n == 1 {
                            // Claim 50 bytes but drop connection after 2 bytes to simulate mid-body drop.
                            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 50\r\nConnection: close\r\n\r\n{\"";
                            let _ = stream.write_all(head.as_bytes()).await;
                            let _ = stream.shutdown().await;
                        } else {
                            let body = r#"{"speedScale":1.0}"#;
                            let head = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            );
                            let _ = stream.write_all(head.as_bytes()).await;
                            let _ = stream.shutdown().await;
                        }
                    }
                    "/synthesis" => {
                        let body = b"RIFFWAVE";
                        let head = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = stream.write_all(head.as_bytes()).await;
                        let _ = stream.write_all(body).await;
                        let _ = stream.shutdown().await;
                    }
                    _ => {}
                }
            });
        }
    });

    let client = VoicevoxClient::new(
        format!("http://{addr}"),
        Duration::from_secs(2),
        1,
        Duration::from_millis(5),
    )
    .unwrap();
    let wav = client
        .synthesize_chunk(
            "retry-body",
            3,
            1.0,
            Instant::now() + Duration::from_secs(5),
        )
        .await
        .unwrap();
    assert_eq!(wav, b"RIFFWAVE");
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    server.abort();

    // Malformed JSON must not be retried.
    let bad_attempts = Arc::new(AtomicUsize::new(0));
    let bad_clone = Arc::clone(&bad_attempts);
    let (bad_url, bad_handle) = spawn_mock_server(move |_| {
        let bad = Arc::clone(&bad_clone);
        async move {
            bad.fetch_add(1, Ordering::SeqCst);
            MockResponse::json(200, "{not-json")
        }
    })
    .await;

    let bad_client =
        VoicevoxClient::new(bad_url, Duration::from_secs(2), 2, Duration::from_millis(5)).unwrap();
    let err = bad_client
        .synthesize_chunk("bad-json", 3, 1.0, Instant::now() + Duration::from_secs(5))
        .await
        .unwrap_err();
    assert!(matches!(err, VoicevoxError::InvalidResponse(_)));
    assert_eq!(bad_attempts.load(Ordering::SeqCst), 1);
    bad_handle.abort();
}

#[tokio::test]
async fn transport_error_strips_request_url_and_text_query() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let client = VoicevoxClient::new(
        format!("http://127.0.0.1:{port}"),
        Duration::from_secs(2),
        0,
        Duration::ZERO,
    )
    .unwrap();
    let err = client
        .synthesize_chunk(
            "SECRET_PHRASE_XYZ",
            3,
            1.0,
            Instant::now() + Duration::from_secs(2),
        )
        .await
        .unwrap_err();
    let rendered = err.to_string();
    assert!(
        !rendered.contains("SECRET_PHRASE_XYZ") && !rendered.contains("/audio_query"),
        "error leaked URL/text: {rendered}"
    );
}

#[tokio::test]
async fn list_voices_retries_beyond_two_retries_with_full_backoff_budget() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let attempts_clone = Arc::clone(&attempts);
    let (base_url, handle) = spawn_mock_server(move |_| {
        let attempts = Arc::clone(&attempts_clone);
        async move {
            let n = attempts.fetch_add(1, Ordering::SeqCst) + 1;
            if n <= 3 {
                return MockResponse::json(503, "busy");
            }
            MockResponse::json(
                200,
                r#"[{"name":"Voice B","speaker_uuid":"uuid-b","styles":[{"name":"Normal","id":7}]}]"#,
            )
        }
    })
    .await;

    // With request_timeout=10ms, max_retries=3, retry_delay=20ms:
    // total backoff = 20 + 40 + 80 = 140ms > fixed 4 * 20ms = 80ms budget.
    let client = VoicevoxClient::new(
        base_url,
        Duration::from_millis(10),
        3,
        Duration::from_millis(20),
    )
    .unwrap();
    let voices = client.list_voices().await.unwrap();
    assert_eq!(attempts.load(Ordering::SeqCst), 4);
    assert_eq!(voices.len(), 1);
    assert_eq!(voices[0].id, 7);

    handle.abort();
}
