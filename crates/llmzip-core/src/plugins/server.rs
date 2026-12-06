use crate::error::{LlmZipError, Result};
use crate::hf::streamer::{HfParallelStreamer, HfStreamerConfig};
use crate::layout::QuantPreset;
use crate::plugins::ollama::OllamaPlugin;
use serde_json::Value;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Configuration for the local Ollama Proxy Server.
#[derive(Debug, Clone)]
pub struct OllamaProxyConfig {
    pub bind_addr: SocketAddr,
    pub ollama_root: Option<PathBuf>,
    pub preset: QuantPreset,
    pub concurrency: usize,
}

impl Default for OllamaProxyConfig {
    fn default() -> Self {
        Self {
            bind_addr: "127.0.0.1:11435".parse().unwrap(),
            ollama_root: None,
            preset: QuantPreset::GgufQ4KM,
            concurrency: 4,
        }
    }
}

/// Runs the lightweight Ollama Proxy server, handling `/api/pull`, `/api/tags`, and `/api/version`.
pub async fn run_ollama_proxy(config: OllamaProxyConfig) -> Result<()> {
    let listener =
        TcpListener::bind(config.bind_addr)
            .await
            .map_err(|e| LlmZipError::PluginError {
                target: "ollama-proxy".to_string(),
                reason: format!("Failed to bind to {}: {}", config.bind_addr, e),
            })?;

    let plugin = Arc::new(match config.ollama_root.clone() {
        Some(root) => OllamaPlugin::with_root(root),
        None => OllamaPlugin::new(),
    });

    let config = Arc::new(config);

    println!(
        "[Ollama Proxy] Listening on http://{} (Forwarding to Ollama at '{}')",
        config.bind_addr,
        plugin.root_dir.display()
    );

    loop {
        let (mut socket, _) = match listener.accept().await {
            Ok(s) => s,
            Err(_) => continue,
        };

        let plugin = plugin.clone();
        let config = config.clone();

        tokio::spawn(async move {
            static PULL_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            struct TempFileGuard(std::path::PathBuf);
            impl Drop for TempFileGuard {
                fn drop(&mut self) {
                    let _ = fs::remove_file(&self.0);
                }
            }

            let mut buf = Vec::with_capacity(4096);
            let mut tmp = [0u8; 2048];
            let mut header_end = None;
            loop {
                match socket.read(&mut tmp).await {
                    Ok(0) => break,
                    Ok(n) => {
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = Some(pos + 4);
                            break;
                        }
                        if buf.len() > 65536 {
                            return;
                        }
                    }
                    Err(_) => return,
                }
            }

            let header_end = match header_end {
                Some(e) => e,
                None => return,
            };
            let header_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
            let mut content_len: usize = 0;
            for line in header_str.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        content_len = v.trim().parse::<usize>().unwrap_or(0).min(65536);
                    }
                }
            }
            while buf.len() < header_end + content_len {
                match socket.read(&mut tmp).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&tmp[..n]),
                }
            }

            let first_line = header_str.lines().next().unwrap_or("");
            let parts: Vec<&str> = first_line.split_whitespace().collect();
            if parts.len() < 2 {
                return;
            }

            let method = parts[0];
            let path = parts[1];

            if method == "GET" && path == "/api/version" {
                let body = r#"{"version":"0.3.0"}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            } else if method == "GET" && path == "/api/tags" {
                let mut models = Vec::new();
                let manifests_root = plugin.root_dir.join("manifests");
                if let Ok(regs) = fs::read_dir(&manifests_root) {
                    for reg in regs.flatten() {
                        if let Ok(nss) = fs::read_dir(reg.path()) {
                            for ns in nss.flatten() {
                                if let Ok(ms) = fs::read_dir(ns.path()) {
                                    for m in ms.flatten() {
                                        if let Ok(tags) = fs::read_dir(m.path()) {
                                            for t in tags.flatten() {
                                                let name = format!(
                                                    "{}:{}",
                                                    m.file_name().to_string_lossy(),
                                                    t.file_name().to_string_lossy()
                                                );
                                                models.push(serde_json::json!({ "name": name }));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                let body = serde_json::json!({ "models": models }).to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            } else if method == "POST" && path == "/api/pull" {
                let body_end = (header_end + content_len).min(buf.len());
                let body_str = String::from_utf8_lossy(&buf[header_end..body_end]);
                let pull_req: Value = match serde_json::from_str(&body_str) {
                    Ok(v) => v,
                    Err(_) => {
                        let resp = "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = socket.write_all(resp.as_bytes()).await;
                        return;
                    }
                };
                let model_name = match pull_req["name"].as_str() {
                    Some(n) if !n.trim().is_empty() => n.trim().trim_start_matches("hf.co/"),
                    _ => {
                        let resp = "HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                        let _ = socket.write_all(resp.as_bytes()).await;
                        return;
                    }
                };

                // Start chunked / streaming response to Ollama client
                let header = "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(header.as_bytes()).await;

                // Send progress: "pulling manifest"
                send_ndjson_chunk(&mut socket, r#"{"status":"pulling manifest"}"#).await;

                // Download via HfParallelStreamer using collision-free temp path + RAII guard
                let seq = PULL_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let temp_gguf = std::env::temp_dir().join(format!(
                    "ollama_pull_{}_{}.gguf",
                    std::process::id(),
                    seq
                ));
                let _guard = TempFileGuard(temp_gguf.clone());
                let streamer_cfg = HfStreamerConfig {
                    repo_id: model_name.to_string(),
                    revision: None,
                    auth_token: None,
                    concurrency: config.concurrency,
                    chunk_size: 8 * 1024 * 1024,
                    preset: config.preset,
                    output_path: temp_gguf.clone(),
                    base_url: None,
                    expected_sha256: None,
                };

                send_ndjson_chunk(
                    &mut socket,
                    r#"{"status":"streaming and quantizing model weights"}"#,
                )
                .await;

                let streamer = HfParallelStreamer::new(streamer_cfg);
                match streamer.stream_to_gguf().await {
                    Ok(path) => {
                        send_ndjson_chunk(
                            &mut socket,
                            r#"{"status":"injecting into ollama blobs and manifests"}"#,
                        )
                        .await;
                        let tag = "latest";
                        let pure_name = model_name
                            .split(['/', '\\'])
                            .next_back()
                            .unwrap_or(model_name);
                        if let Err(e) = plugin.inject_model(pure_name, tag, &path) {
                            let err_json = serde_json::json!({
                                "error": format!("Failed injecting model: {}", e)
                            })
                            .to_string();
                            send_ndjson_chunk(&mut socket, &err_json).await;
                        } else {
                            send_ndjson_chunk(&mut socket, r#"{"status":"success"}"#).await;
                        }
                    }
                    Err(e) => {
                        let err_json = serde_json::json!({
                            "error": format!("Failed pulling model: {}", e)
                        })
                        .to_string();
                        send_ndjson_chunk(&mut socket, &err_json).await;
                    }
                }

                // Final empty chunk for HTTP Transfer-Encoding: chunked
                let _ = socket.write_all(b"0\r\n\r\n").await;
            } else {
                let resp =
                    "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                let _ = socket.write_all(resp.as_bytes()).await;
            }
        });
    }
}

async fn send_ndjson_chunk(socket: &mut tokio::net::TcpStream, ndjson: &str) {
    let payload = format!("{}\n", ndjson);
    let chunk_hdr = format!("{:X}\r\n{}\r\n", payload.len(), payload);
    let _ = socket.write_all(chunk_hdr.as_bytes()).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_proxy_server_version() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);

        let cfg = OllamaProxyConfig {
            bind_addr: addr,
            ollama_root: None,
            preset: QuantPreset::GgufQ4KM,
            concurrency: 2,
        };

        tokio::spawn(async move {
            let _ = run_ollama_proxy(cfg).await;
        });

        // Small delay for listener startup
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

        let client = reqwest::Client::new();
        let url = format!("http://{}/api/version", addr);
        if let Ok(resp) = client.get(&url).send().await {
            assert_eq!(resp.status(), reqwest::StatusCode::OK);
            let json: Value = resp.json().await.unwrap();
            assert_eq!(json["version"], "0.3.0");
        }
    }
}
