use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use vvoxd::api::{AppState, build_router};
use vvoxd::config::Config;
use vvoxd::queue::SynthesisQueue;
use vvoxd::voicevox::VoicevoxClient;

fn make_wav(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let riff_len = 36 + data_len;
    let byte_rate = sample_rate * 2;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

#[derive(Debug, Clone)]
struct RecordedReq {
    path: String,
    query: HashMap<String, String>,
    body: Vec<u8>,
}

struct MockReply {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
    delay: Duration,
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
                out.push(u8::from_str_radix(hex, 16).unwrap_or(0));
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

async fn read_req(stream: &mut TcpStream) -> Option<RecordedReq> {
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
    let target = lines.next()?.split_whitespace().nth(1)?;
    let (path, raw_query) = target.split_once('?').unwrap_or((target, ""));
    let query = raw_query
        .split('&')
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((decode_query_component(k), decode_query_component(v)))
        })
        .collect();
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
    Some(RecordedReq {
        path: path.to_string(),
        query,
        body: buf[body_start..(body_start + content_length).min(buf.len())].to_vec(),
    })
}

async fn spawn_mock_voicevox<F, Fut>(handler: F) -> (String, tokio::task::JoinHandle<()>)
where
    F: Fn(RecordedReq) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = MockReply> + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handler = Arc::new(handler);
    let task = tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                let Some(req) = read_req(&mut stream).await else {
                    return;
                };
                let reply = handler(req).await;
                if !reply.delay.is_zero() {
                    tokio::time::sleep(reply.delay).await;
                }
                let head = format!(
                    "HTTP/1.1 {} OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.status,
                    reply.content_type,
                    reply.body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&reply.body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    (format!("http://{addr}"), task)
}

async fn spawn_gateway(config: Config) -> (String, tokio::task::JoinHandle<()>) {
    let voicevox = Arc::new(
        VoicevoxClient::new(
            &config.voicevox_url,
            Duration::from_millis(config.voicevox_timeout_ms),
            config.max_retries,
            Duration::from_millis(config.retry_delay_ms),
        )
        .unwrap(),
    );
    let queue = Arc::new(SynthesisQueue::new(config.max_queue_depth));
    let app = build_router(AppState {
        config: Arc::new(config),
        voicevox,
        queue,
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}"), task)
}

fn test_config(voicevox_url: String) -> Config {
    Config {
        port: 0,
        voicevox_url,
        default_speaker: 3,
        mp3_bitrate_kbps: 96,
        request_timeout_ms: 5_000,
        voicevox_timeout_ms: 5_000,
        synthesis_timeout_ms: 5_000,
        max_retries: 0,
        retry_delay_ms: 0,
        max_body_bytes: 262_144,
        max_input_chars: 10_000,
        max_chunk_chars: 120,
        max_segments: 200,
        max_queue_depth: 32,
        sentence_pause_ms: 250,
        paragraph_pause_ms: 600,
        speaker_change_pause_ms: 400,
        topic_break_pause_ms: 700,
    }
}

fn assert_openai_error(body: &Value, expected_type: &str) {
    assert!(body["error"]["message"].is_string(), "body={body}");
    assert_eq!(body["error"]["type"].as_str(), Some(expected_type));
    assert!(body["error"]["code"].is_string(), "body={body}");
}

#[tokio::test]
async fn healthz_voices_dialogue_mp3_and_wav_work_end_to_end() {
    let sample_wav = Arc::new(make_wav(24_000, &vec![500i16; 2_400]));
    let recorded_speeds = Arc::new(Mutex::new(Vec::<f64>::new()));
    let speeds_clone = Arc::clone(&recorded_speeds);
    let wav_clone = Arc::clone(&sample_wav);

    let (vv_url, vv_task) = spawn_mock_voicevox(move |req| {
        let wav = Arc::clone(&wav_clone);
        let speeds = Arc::clone(&speeds_clone);
        async move {
            match req.path.as_str() {
                "/speakers" => MockReply {
                    status: 200,
                    content_type: "application/json",
                    body: br#"[{"name":"Alpha","speaker_uuid":"u1","styles":[{"name":"Normal","id":3}]}]"#
                        .to_vec(),
                    delay: Duration::ZERO,
                },
                "/audio_query" => MockReply {
                    status: 200,
                    content_type: "application/json",
                    body: br#"{"speedScale":1.0}"#.to_vec(),
                    delay: Duration::ZERO,
                },
                "/synthesis" => {
                    let v: Value = serde_json::from_slice(&req.body).unwrap();
                    speeds.lock().await.push(v["speedScale"].as_f64().unwrap());
                    MockReply {
                        status: 200,
                        content_type: "audio/wav",
                        body: wav.as_ref().clone(),
                        delay: Duration::ZERO,
                    }
                }
                _ => MockReply {
                    status: 404,
                    content_type: "application/json",
                    body: b"{}".to_vec(),
                    delay: Duration::ZERO,
                },
            }
        }
    })
    .await;

    let (gw_url, gw_task) = spawn_gateway(test_config(vv_url)).await;
    let client = reqwest::Client::new();

    // GET /healthz
    let health = client
        .get(format!("{gw_url}/healthz"))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), 200);
    assert_eq!(
        health.json::<Value>().await.unwrap(),
        json!({"status": "ok"})
    );

    // GET /v1/voices
    let voices = client
        .get(format!("{gw_url}/v1/voices"))
        .send()
        .await
        .unwrap();
    assert_eq!(voices.status(), 200);
    let voices_json: Value = voices.json().await.unwrap();
    assert_eq!(voices_json["voices"][0]["id"], 3);
    assert_eq!(voices_json["voices"][0]["name"], "Alpha (Normal)");

    // POST /v1/audio/dialogue (default mp3, headerless CBR)
    let mp3_res = client
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .json(&json!({
            "speed": 1.1,
            "segments": [
                { "text": "一つ目。", "voice": "3" },
                { "text": "二つ目。", "voice": 2, "speed": 1.3 }
            ]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(mp3_res.status(), 200);
    assert_eq!(mp3_res.headers().get("content-type").unwrap(), "audio/mpeg");
    let content_len: usize = mp3_res
        .headers()
        .get("content-length")
        .unwrap()
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    let mp3_bytes = mp3_res.bytes().await.unwrap();
    assert_eq!(mp3_bytes.len(), content_len);
    assert_eq!(mp3_bytes[0], 0xFF);
    assert_eq!(mp3_bytes.len() % 288, 0);
    assert!(!mp3_bytes.windows(4).any(|w| w == b"Info" || w == b"Xing"));

    let speeds = recorded_speeds.lock().await.clone();
    assert_eq!(speeds.len(), 2);
    assert!((speeds[0] - 1.1).abs() < 1e-4);
    assert!((speeds[1] - 1.3).abs() < 1e-4);

    // POST /v1/audio/dialogue (wav): 2 chunks (2400 each) + 400ms speaker change silence (9600) = 14400 samples.
    let wav_res = client
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .json(&json!({
            "response_format": "wav",
            "segments": [
                { "text": "一。", "voice": 3 },
                { "text": "二。", "voice": 2 }
            ]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(wav_res.status(), 200);
    assert_eq!(wav_res.headers().get("content-type").unwrap(), "audio/wav");
    let wav_bytes = wav_res.bytes().await.unwrap();
    assert_eq!(wav_bytes.len(), 44 + (2_400 + 9_600 + 2_400) * 2);

    gw_task.abort();
    vv_task.abort();
}

#[tokio::test]
async fn enforces_400_404_413_with_openai_error_json() {
    let mut cfg = test_config("http://127.0.0.1:1".to_string());
    cfg.max_body_bytes = 256;
    cfg.max_input_chars = 10;
    cfg.max_segments = 2;
    let (gw_url, gw_task) = spawn_gateway(cfg).await;
    let client = reqwest::Client::new();

    // 404 unknown route / unaliased path
    let not_found = client
        .post(format!("{gw_url}/audio/dialogue"))
        .json(&json!({ "segments": [{ "text": "hi" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(not_found.status(), 404);
    assert_openai_error(&not_found.json().await.unwrap(), "not_found_error");

    // 400 cases
    let bad_cases = vec![
        "{invalid".to_string(),
        json!({ "segments": [], }).to_string(),
        json!({ "unknown": true, "segments": [{ "text": "hi" }] }).to_string(),
        json!({ "segments": [{ "text": "   " }] }).to_string(),
        json!({ "segments": [{ "text": "hi", "extra": 1 }] }).to_string(),
        json!({ "segments": [{ "text": "hi", "voice": "" }] }).to_string(),
        json!({ "segments": [{ "text": "hi", "voice": "abc" }] }).to_string(),
        json!({ "segments": [{ "text": "hi", "voice": -1 }] }).to_string(),
        json!({ "segments": [{ "text": "hi", "voice": 1.5 }] }).to_string(),
        json!({ "segments": [{ "text": "hi", "voice": true }] }).to_string(),
        json!({ "speed": 0.4, "segments": [{ "text": "hi" }] }).to_string(),
        json!({ "segments": [{ "text": "hi", "speed": 2.1 }] }).to_string(),
        json!({ "segments": [{ "text": "hi", "pause_after_ms": 5001 }] }).to_string(),
        json!({ "response_format": "opus", "segments": [{ "text": "hi" }] }).to_string(),
    ];
    for body in bad_cases {
        let res = client
            .post(format!("{gw_url}/v1/audio/dialogue"))
            .header("content-type", "application/json")
            .body(body.clone())
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), 400, "body={body}");
        assert_openai_error(&res.json().await.unwrap(), "invalid_request_error");
    }

    // 413 body bytes
    let huge = format!(r#"{{"segments":[{{"text":"{}"}}]}}"#, "a".repeat(300));
    let res_body = client
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .header("content-type", "application/json")
        .body(huge)
        .send()
        .await
        .unwrap();
    assert_eq!(res_body.status(), 413);
    assert_openai_error(&res_body.json().await.unwrap(), "invalid_request_error");

    // 413 total chars
    let res_chars = client
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .json(&json!({ "segments": [{ "text": "あ".repeat(11) }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res_chars.status(), 413);

    // 413 max segments
    let res_segs = client
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .json(&json!({ "segments": [{ "text": "a" }, { "text": "b" }, { "text": "c" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res_segs.status(), 413);

    gw_task.abort();
}

#[tokio::test]
async fn returns_502_on_sample_rate_mismatch_across_chunks() {
    let call_idx = Arc::new(AtomicUsize::new(0));
    let idx_clone = Arc::clone(&call_idx);
    let (vv_url, vv_task) = spawn_mock_voicevox(move |req| {
        let idx = Arc::clone(&idx_clone);
        async move {
            match req.path.as_str() {
                "/audio_query" => MockReply {
                    status: 200,
                    content_type: "application/json",
                    body: br#"{"speedScale":1.0}"#.to_vec(),
                    delay: Duration::ZERO,
                },
                "/synthesis" => {
                    let rate = if idx.fetch_add(1, Ordering::SeqCst) == 0 {
                        24_000
                    } else {
                        48_000
                    };
                    MockReply {
                        status: 200,
                        content_type: "audio/wav",
                        body: make_wav(rate, &[0i16; 240]),
                        delay: Duration::ZERO,
                    }
                }
                _ => MockReply {
                    status: 404,
                    content_type: "application/json",
                    body: b"{}".to_vec(),
                    delay: Duration::ZERO,
                },
            }
        }
    })
    .await;

    let (gw_url, gw_task) = spawn_gateway(test_config(vv_url)).await;
    let res = reqwest::Client::new()
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .json(&json!({
            "response_format": "wav",
            "segments": [{ "text": "一。二。" }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 502);
    assert_openai_error(&res.json().await.unwrap(), "upstream_error");

    gw_task.abort();
    vv_task.abort();
}

#[tokio::test]
async fn voices_bypass_queue_and_backpressure_503_timeout_504_and_disconnect_release() {
    let synth_active = Arc::new(AtomicUsize::new(0));
    let synth_max = Arc::new(AtomicUsize::new(0));
    let active_clone = Arc::clone(&synth_active);
    let max_clone = Arc::clone(&synth_max);

    let (vv_url, vv_task) = spawn_mock_voicevox(move |req| {
        let active = Arc::clone(&active_clone);
        let max = Arc::clone(&max_clone);
        async move {
            match req.path.as_str() {
                "/speakers" => MockReply {
                    status: 200,
                    content_type: "application/json",
                    body: br#"[{"name":"Fast","speaker_uuid":"u","styles":[{"name":"Normal","id":1}]}]"#
                        .to_vec(),
                    delay: Duration::ZERO,
                },
                "/audio_query" => {
                    let is_slow = req
                        .query
                        .get("text")
                        .is_some_and(|t| t.contains("slow"));
                    MockReply {
                        status: 200,
                        content_type: "application/json",
                        body: br#"{"speedScale":1.0}"#.to_vec(),
                        delay: if is_slow {
                            Duration::from_millis(350)
                        } else {
                            Duration::ZERO
                        },
                    }
                }
                "/synthesis" => {
                    let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
                    max.fetch_max(cur, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    active.fetch_sub(1, Ordering::SeqCst);
                    MockReply {
                        status: 200,
                        content_type: "audio/wav",
                        body: make_wav(24_000, &[0i16; 240]),
                        delay: Duration::ZERO,
                    }
                }
                _ => MockReply {
                    status: 404,
                    content_type: "application/json",
                    body: b"{}".to_vec(),
                    delay: Duration::ZERO,
                },
            }
        }
    })
    .await;

    let mut cfg = test_config(vv_url);
    cfg.max_queue_depth = 1;
    cfg.synthesis_timeout_ms = 200;
    let (gw_url, gw_task) = spawn_gateway(cfg).await;
    let client = reqwest::Client::new();

    // Fill active slot + single waiter slot with slow requests -> both will time out with 504.
    let u1 = format!("{gw_url}/v1/audio/dialogue");
    let c1 = client.clone();
    let f1 = tokio::spawn(async move {
        c1.post(u1)
            .json(&json!({ "segments": [{ "text": "slow-1" }] }))
            .send()
            .await
            .unwrap()
    });
    tokio::time::sleep(Duration::from_millis(25)).await;

    // GET /v1/voices must bypass the occupied synthesis queue immediately.
    let voices = client
        .get(format!("{gw_url}/v1/voices"))
        .send()
        .await
        .unwrap();
    assert_eq!(voices.status(), 200);

    let u2 = format!("{gw_url}/v1/audio/dialogue");
    let c2 = client.clone();
    let f2 = tokio::spawn(async move {
        c2.post(u2)
            .json(&json!({ "segments": [{ "text": "slow-2" }] }))
            .send()
            .await
            .unwrap()
    });
    tokio::time::sleep(Duration::from_millis(25)).await;

    // Third request overflows active(1) + max_queue_depth(1) -> 503.
    let r3 = client
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .json(&json!({ "segments": [{ "text": "overflow" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(r3.status(), 503);
    assert_openai_error(&r3.json().await.unwrap(), "server_error");

    assert_eq!(f1.await.unwrap().status(), 504);
    assert_eq!(f2.await.unwrap().status(), 504);

    // Next fast request succeeds immediately once timed-out requests released the queue.
    let ok = client
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .json(&json!({ "segments": [{ "text": "fast" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), 200);
    assert_eq!(synth_max.load(Ordering::SeqCst), 1);

    gw_task.abort();
    vv_task.abort();
}

#[tokio::test]
async fn client_disconnect_releases_queue_for_next_request() {
    let (vv_url, vv_task) = spawn_mock_voicevox(|req| async move {
        match req.path.as_str() {
            "/audio_query" => {
                let is_slow = req.query.get("text").is_some_and(|t| t.contains("slow"));
                MockReply {
                    status: 200,
                    content_type: "application/json",
                    body: br#"{"speedScale":1.0}"#.to_vec(),
                    delay: if is_slow {
                        Duration::from_secs(2)
                    } else {
                        Duration::ZERO
                    },
                }
            }
            "/synthesis" => MockReply {
                status: 200,
                content_type: "audio/wav",
                body: make_wav(24_000, &[0i16; 240]),
                delay: Duration::ZERO,
            },
            _ => MockReply {
                status: 404,
                content_type: "application/json",
                body: b"{}".to_vec(),
                delay: Duration::ZERO,
            },
        }
    })
    .await;

    let mut cfg = test_config(vv_url);
    cfg.synthesis_timeout_ms = 5_000;
    cfg.voicevox_timeout_ms = 5_000;
    let (gw_url, gw_task) = spawn_gateway(cfg).await;
    let gw_addr = gw_url.strip_prefix("http://").unwrap().to_string();

    // Send a slow request over a raw socket and disconnect immediately.
    let mut raw = TcpStream::connect(&gw_addr).await.unwrap();
    let payload = r#"{"segments":[{"text":"slow"}]}"#;
    let req = format!(
        "POST /v1/audio/dialogue HTTP/1.1\r\nHost: {gw_addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    raw.write_all(req.as_bytes()).await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    drop(raw);

    // Note: HTTP/1.1 disconnect cancellation works best when polled against socket readability.
    // Give the gateway a brief moment to detect EOF and abort the in-flight request.
    let start = tokio::time::Instant::now();
    let ok = reqwest::Client::new()
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .json(&json!({ "segments": [{ "text": "fast" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), 200);
    assert!(
        start.elapsed() < Duration::from_millis(800),
        "expected disconnect to release queue quickly, took {:?}",
        start.elapsed()
    );

    gw_task.abort();
    vv_task.abort();
}

#[tokio::test]
async fn upstream_error_response_does_not_leak_echoed_input_text() {
    let (vv_url, vv_task) = spawn_mock_voicevox(|_| async {
        MockReply {
            status: 500,
            content_type: "text/plain",
            body: b"upstream echoed SECRET_ECHO_TEXT".to_vec(),
            delay: Duration::ZERO,
        }
    })
    .await;

    let (gw_url, gw_task) = spawn_gateway(test_config(vv_url)).await;
    let res = reqwest::Client::new()
        .post(format!("{gw_url}/v1/audio/dialogue"))
        .json(&json!({ "segments": [{ "text": "SECRET_ECHO_TEXT" }] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 502);
    let body = res.text().await.unwrap();
    assert!(
        !body.contains("SECRET_ECHO_TEXT"),
        "502 response leaked echoed input text: {body}"
    );
    assert!(
        body.contains("500"),
        "expected status code in sanitized error: {body}"
    );

    gw_task.abort();
    vv_task.abort();
}
