use crate::error::{LlmZipError, Result};
#[cfg(not(windows))]
use std::path::PathBuf;

/// Converts a `pipe://<name>` URI into the platform-specific pipe path.
/// - Windows: `\\.\pipe\<name>`
/// - Unix: `/tmp/<name>`
pub fn parse_pipe_uri(uri: &str) -> String {
    let clean = uri.trim();
    if let Some(name) = clean.strip_prefix("pipe://") {
        #[cfg(windows)]
        {
            format!(r"\\.\pipe\{}", name)
        }
        #[cfg(not(windows))]
        {
            format!("/tmp/{}", name)
        }
    } else {
        clean.to_string()
    }
}

/// Cross-platform Named Pipe (Windows) and Unix FIFO (Linux/macOS) abstraction.
pub struct LlmZipPipe {
    pub path: String,
    #[cfg(windows)]
    server: Option<tokio::net::windows::named_pipe::NamedPipeServer>,
    #[cfg(not(windows))]
    fifo_path: Option<PathBuf>,
    #[cfg(not(windows))]
    file: Option<tokio::fs::File>,
}

impl LlmZipPipe {
    /// Creates a new named pipe server at the specified URI or platform path.
    pub fn create(pipe_uri: &str) -> Result<Self> {
        let clean = pipe_uri.trim();
        if clean.is_empty() || clean.contains('\0') || clean.contains("..") {
            return Err(LlmZipError::PipeError {
                pipe_path: pipe_uri.to_string(),
                reason: "Invalid or unsafe pipe URI (empty, null byte, or '..' traversal rejected)"
                    .to_string(),
            });
        }
        if let Some(name) = clean.strip_prefix("pipe://") {
            if name.is_empty() || name.contains('/') || name.contains('\\') || name.starts_with('-')
            {
                return Err(LlmZipError::PipeError {
                    pipe_path: pipe_uri.to_string(),
                    reason: "Invalid pipe:// name (slashes and leading '-' are forbidden)"
                        .to_string(),
                });
            }
        }
        let path = parse_pipe_uri(clean);

        #[cfg(windows)]
        {
            let server = tokio::net::windows::named_pipe::ServerOptions::new()
                .first_pipe_instance(true)
                .create(&path)
                .map_err(|e| LlmZipError::PipeError {
                    pipe_path: path.clone(),
                    reason: format!("Failed creating Windows Named Pipe: {}", e),
                })?;

            Ok(Self {
                path,
                server: Some(server),
            })
        }

        #[cfg(not(windows))]
        {
            use std::os::unix::fs::FileTypeExt;
            let fifo_buf = PathBuf::from(&path);
            if let Ok(meta) = std::fs::symlink_metadata(&fifo_buf) {
                if meta.file_type().is_fifo() {
                    let _ = std::fs::remove_file(&fifo_buf);
                } else {
                    return Err(LlmZipError::PipeError {
                        pipe_path: path.clone(),
                        reason: "Refusing to overwrite non-FIFO file at pipe path".to_string(),
                    });
                }
            }
            // Create Unix FIFO using mkfifo command with '--' option separator
            let status = std::process::Command::new("mkfifo")
                .arg("--")
                .arg(&path)
                .status()
                .map_err(|e| LlmZipError::PipeError {
                    pipe_path: path.clone(),
                    reason: format!("Failed executing mkfifo: {}", e),
                })?;

            if !status.success() {
                return Err(LlmZipError::PipeError {
                    pipe_path: path.clone(),
                    reason: "mkfifo command failed".to_string(),
                });
            }

            Ok(Self {
                path,
                fifo_path: Some(fifo_buf),
                file: None,
            })
        }
    }

    /// Asynchronously waits for a client (e.g. `llama-cli`) to connect to the pipe.
    pub async fn wait_for_reader(&mut self) -> Result<()> {
        #[cfg(windows)]
        {
            if let Some(ref mut server) = self.server {
                server.connect().await.map_err(|e| LlmZipError::PipeError {
                    pipe_path: self.path.clone(),
                    reason: format!("Client connection failed: {}", e),
                })?;
            }
            Ok(())
        }

        #[cfg(not(windows))]
        {
            let f = tokio::fs::OpenOptions::new()
                .write(true)
                .open(&self.path)
                .await
                .map_err(|e| LlmZipError::PipeError {
                    pipe_path: self.path.clone(),
                    reason: format!("Failed opening FIFO for writing: {}", e),
                })?;
            self.file = Some(f);
            Ok(())
        }
    }

    /// Asynchronously writes bytes into the pipe, catching BrokenPipe on reader disconnect.
    pub async fn write_all(&mut self, data: &[u8]) -> Result<()> {
        #[cfg(windows)]
        {
            use tokio::io::AsyncWriteExt;
            if let Some(ref mut server) = self.server {
                server.write_all(data).await.map_err(|e| {
                    if e.kind() == std::io::ErrorKind::BrokenPipe {
                        LlmZipError::PipeError {
                            pipe_path: self.path.clone(),
                            reason: "Client disconnected unexpectedly (Broken pipe)".to_string(),
                        }
                    } else {
                        LlmZipError::PipeError {
                            pipe_path: self.path.clone(),
                            reason: format!("Write to pipe failed: {}", e),
                        }
                    }
                })?;
            }
            Ok(())
        }

        #[cfg(not(windows))]
        {
            use tokio::io::AsyncWriteExt;
            let f = self.file.as_mut().ok_or_else(|| LlmZipError::PipeError {
                pipe_path: self.path.clone(),
                reason: "FIFO writer not initialized; call wait_for_reader() first".to_string(),
            })?;
            f.write_all(data).await.map_err(|e| {
                if e.kind() == std::io::ErrorKind::BrokenPipe {
                    LlmZipError::PipeError {
                        pipe_path: self.path.clone(),
                        reason: "Client disconnected unexpectedly (Broken pipe)".to_string(),
                    }
                } else {
                    LlmZipError::PipeError {
                        pipe_path: self.path.clone(),
                        reason: format!("Write to FIFO failed: {}", e),
                    }
                }
            })?;
            Ok(())
        }
    }

    /// Flushes any buffered bytes in the pipe.
    pub async fn flush(&mut self) -> Result<()> {
        #[cfg(windows)]
        {
            use tokio::io::AsyncWriteExt;
            if let Some(ref mut server) = self.server {
                server.flush().await.map_err(|e| LlmZipError::PipeError {
                    pipe_path: self.path.clone(),
                    reason: format!("Pipe flush failed: {}", e),
                })?;
            }
            Ok(())
        }

        #[cfg(not(windows))]
        {
            use tokio::io::AsyncWriteExt;
            let f = self.file.as_mut().ok_or_else(|| LlmZipError::PipeError {
                pipe_path: self.path.clone(),
                reason: "FIFO writer not initialized; call wait_for_reader() first".to_string(),
            })?;
            f.flush().await.map_err(|e| LlmZipError::PipeError {
                pipe_path: self.path.clone(),
                reason: format!("FIFO flush failed: {}", e),
            })?;
            Ok(())
        }
    }
}

impl Drop for LlmZipPipe {
    fn drop(&mut self) {
        #[cfg(not(windows))]
        {
            if let Some(ref p) = self.fifo_path {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_pipe_uri() {
        let uri = "pipe://llama_model";
        let parsed = parse_pipe_uri(uri);
        #[cfg(windows)]
        assert_eq!(parsed, r"\\.\pipe\llama_model");
        #[cfg(not(windows))]
        assert_eq!(parsed, "/tmp/llama_model");

        let raw = "/custom/path/to/fifo";
        assert_eq!(parse_pipe_uri(raw), raw);
    }
}
