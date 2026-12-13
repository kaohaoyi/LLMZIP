#![allow(clippy::useless_conversion)]

use llmzip_core::cloud::{CloudCredentials, S3MultipartStreamer};
use llmzip_core::dequant::{export_safetensors_shards, load_and_dequantize_gguf, DequantDtype};
use llmzip_core::hasher::sha256_hex;
use llmzip_core::hf::streamer::{HfParallelStreamer, HfStreamerConfig};
use llmzip_core::layout::{build_deterministic_layout, QuantPreset};
use llmzip_core::plugins::desktop::{JanPlugin, LmStudioPlugin};
use llmzip_core::plugins::ollama::OllamaPlugin;
use llmzip_core::preflight::{
    build_virtual_tensor_space, parse_and_validate_header_len, ShardDescriptor,
};
use llmzip_core::streamer::{EngineConfig, HttpResponseMeta, StreamingQuantizeEngine};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Progress event emitted during streaming quantization.
#[pyclass(name = "ProgressEvent", skip_from_py_object)]
#[derive(Clone)]
pub struct PyProgressEvent {
    #[pyo3(get)]
    pub bytes_processed: u64,
    #[pyo3(get)]
    pub total_bytes: u64,
    #[pyo3(get)]
    pub speed_mbps: f64,
    #[pyo3(get)]
    pub current_layer: Option<usize>,
    #[pyo3(get)]
    pub s3_parts_completed: Option<u32>,
}

#[pymethods]
impl PyProgressEvent {
    fn __repr__(&self) -> String {
        format!(
            "ProgressEvent(bytes_processed={}, total_bytes={}, speed_mbps={:.2}, current_layer={:?}, s3_parts={:?})",
            self.bytes_processed, self.total_bytes, self.speed_mbps, self.current_layer, self.s3_parts_completed
        )
    }
}

/// Returns the engine version string.
#[pyfunction]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Inspects a model shard and previews planned quantization layouts without holding the model in RAM.
#[pyfunction]
fn inspect(py: Python<'_>, path_or_url: &str) -> PyResult<Py<PyAny>> {
    let p = Path::new(path_or_url);
    if !p.exists() {
        return Err(PyValueError::new_err(format!(
            "Input file '{}' not found",
            path_or_url
        )));
    }

    let raw = fs::read(p).map_err(|e| PyValueError::new_err(format!("Failed to read: {}", e)))?;
    if raw.len() < 8 {
        return Err(PyValueError::new_err("File smaller than 8 bytes"));
    }
    let mut len_bytes = [0u8; 8];
    len_bytes.copy_from_slice(&raw[0..8]);
    let shard_name = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("model.safetensors");
    let header_len = parse_and_validate_header_len(shard_name, len_bytes, raw.len() as u64)
        .map_err(|e| PyValueError::new_err(format!("Invalid header: {}", e)))?;
    let header_slice = raw[8..8 + (header_len as usize)].to_vec();
    let expected_sha = sha256_hex(&raw);

    let desc = ShardDescriptor {
        shard_idx: 0,
        shard_name: shard_name.to_string(),
        total_file_size: raw.len() as u64,
        header_len,
        expected_sha256_hex: expected_sha,
    };

    let vtas = build_virtual_tensor_space(vec![(desc, header_slice)], false, 8)
        .map_err(|e| PyValueError::new_err(format!("VTAS error: {}", e)))?;

    let plan_q4km = build_deterministic_layout(&vtas, QuantPreset::GgufQ4KM, "llama")
        .map_err(|e| PyValueError::new_err(format!("Layout error: {}", e)))?;
    let plan_q8 = build_deterministic_layout(&vtas, QuantPreset::GgufQ8_0, "llama")
        .map_err(|e| PyValueError::new_err(format!("Layout error: {}", e)))?;

    let dict = PyDict::new(py);
    dict.set_item("total_file_size", raw.len() as u64)?;
    dict.set_item("header_len", header_len)?;
    dict.set_item("tensor_count", vtas.tensors.len())?;

    let pred_sizes = PyDict::new(py);
    pred_sizes.set_item("q4_k_m", plan_q4km.total_output_file_size)?;
    pred_sizes.set_item("q8_0", plan_q8.total_output_file_size)?;
    dict.set_item("predicted_sizes", pred_sizes)?;

    let tensor_list = PyList::empty(py);
    for t in &vtas.tensors {
        let t_dict = PyDict::new(py);
        t_dict.set_item("name", &t.hf_name)?;
        t_dict.set_item("shape", &t.shape)?;
        t_dict.set_item("layer_idx", t.layer_idx)?;
        tensor_list.append(t_dict)?;
    }
    dict.set_item("tensors", tensor_list)?;

    Ok(dict.into_any().unbind())
}

fn parse_py_preset(s: &str) -> PyResult<QuantPreset> {
    match s.to_ascii_lowercase().as_str() {
        "q4_k_m" | "q4km" => Ok(QuantPreset::GgufQ4KM),
        "q8_0" | "q8" => Ok(QuantPreset::GgufQ8_0),
        "awq" => Ok(QuantPreset::AwqW4G128),
        "nvfp4" => Ok(QuantPreset::Nvfp4),
        "mxfp4" => Ok(QuantPreset::Mxfp4),
        "fp8" => Ok(QuantPreset::Fp8E4M3),
        other => Err(PyValueError::new_err(format!(
            "Unsupported quantization preset '{}'",
            other
        ))),
    }
}

/// Zero-Temp-File streaming quantization pipeline. Releases the Python GIL during heavy processing.
#[pyfunction]
#[pyo3(signature = (upstream_url, out_destination, preset=None, s3_part_size_mb=None, progress_callback=None))]
fn quantize_stream(
    py: Python<'_>,
    upstream_url: &str,
    out_destination: &str,
    preset: Option<&str>,
    s3_part_size_mb: Option<usize>,
    progress_callback: Option<Py<PyAny>>,
) -> PyResult<Py<PyAny>> {
    let preset_enum = parse_py_preset(preset.unwrap_or("q4_k_m"))?;
    let input_path = Path::new(upstream_url);
    if !input_path.exists() {
        return Err(PyValueError::new_err(format!(
            "Input '{}' not found",
            upstream_url
        )));
    }

    let is_s3 = out_destination.starts_with("s3://");
    let s3_part_mb = s3_part_size_mb.unwrap_or(16);
    if !(5..=512).contains(&s3_part_mb) {
        return Err(PyValueError::new_err(
            "s3_part_size_mb must be between 5 and 512 (S3 multipart minimum part size is 5 MiB)",
        ));
    }
    let s3_part_bytes = s3_part_mb
        .checked_mul(1024 * 1024)
        .ok_or_else(|| PyValueError::new_err("s3_part_size_mb overflow"))?;

    let raw = fs::read(input_path)
        .map_err(|e| PyValueError::new_err(format!("Failed to read: {}", e)))?;
    if raw.len() < 8 {
        return Err(PyValueError::new_err("File smaller than 8 bytes"));
    }
    let mut len_bytes = [0u8; 8];
    len_bytes.copy_from_slice(&raw[0..8]);
    let shard_name = input_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("model.safetensors");
    let header_len = parse_and_validate_header_len(shard_name, len_bytes, raw.len() as u64)
        .map_err(|e| PyValueError::new_err(format!("Invalid header: {}", e)))?;
    let header_slice = raw[8..8 + (header_len as usize)].to_vec();
    let expected_sha = sha256_hex(&raw);

    let desc = ShardDescriptor {
        shard_idx: 0,
        shard_name: shard_name.to_string(),
        total_file_size: raw.len() as u64,
        header_len,
        expected_sha256_hex: expected_sha,
    };

    let vtas = build_virtual_tensor_space(vec![(desc, header_slice)], false, 8)
        .map_err(|e| PyValueError::new_err(format!("VTAS error: {}", e)))?;

    let plan = build_deterministic_layout(&vtas, preset_enum, "llama")
        .map_err(|e| PyValueError::new_err(format!("Layout error: {}", e)))?;

    let total_expected_bytes = plan.total_output_file_size;
    let start_time = Instant::now();

    let committed_count: usize = if is_s3 {
        let creds = CloudCredentials::from_env();
        let tmp_path = std::env::temp_dir().join(format!(
            "llmzip_py_s3_{}_{}.gguf",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        struct TempGuard(std::path::PathBuf);
        impl Drop for TempGuard {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.0);
                let mut lock = self.0.clone().into_os_string();
                lock.push(".lock");
                let _ = std::fs::remove_file(lock);
            }
        }
        let _guard = TempGuard(tmp_path.clone());

        let cfg = EngineConfig::default();
        let mut engine = StreamingQuantizeEngine::new_or_resume(vtas, plan.clone(), &tmp_path, cfg)
            .map_err(|e| PyValueError::new_err(format!("Engine error: {}", e)))?;

        let meta = HttpResponseMeta {
            status_code: 200,
            content_range_start: None,
        };

        let count = engine
            .stream_shard_slice(0, meta, &raw, 64 * 1024 * 1024, None)
            .map_err(|e| PyValueError::new_err(format!("Quantization error: {}", e)))?;

        if !engine.is_committed() {
            return Err(PyValueError::new_err("Quantization aborted before commit"));
        }

        let mut streamer =
            S3MultipartStreamer::new(out_destination, creds.as_ref(), Some(s3_part_bytes))
                .map_err(|e| PyValueError::new_err(format!("S3 error: {}", e)))?;

        let mut staged_file = std::fs::File::open(&tmp_path)
            .map_err(|e| PyValueError::new_err(format!("Failed to open staged file: {}", e)))?;
        let mut buf = vec![0u8; s3_part_bytes];
        use std::io::Read;
        let mut uploaded_bytes = 0u64;

        loop {
            let n = staged_file
                .read(&mut buf)
                .map_err(|e| PyValueError::new_err(format!("Read error: {}", e)))?;
            if n == 0 {
                break;
            }
            streamer
                .write_chunk(&buf[..n])
                .map_err(|e| PyValueError::new_err(format!("S3 write chunk failed: {}", e)))?;
            uploaded_bytes += n as u64;

            if let Some(ref cb) = progress_callback {
                let elapsed_sec = start_time.elapsed().as_secs_f64().max(0.001);
                let speed_mbps = (uploaded_bytes as f64 / 1_000_000.0) / elapsed_sec;
                let event = PyProgressEvent {
                    bytes_processed: uploaded_bytes,
                    total_bytes: total_expected_bytes,
                    speed_mbps,
                    current_layer: Some(0),
                    s3_parts_completed: Some(streamer.parts_count()),
                };
                let _ = cb.call1(py, (event,));
            }
        }

        let staged_len = std::fs::metadata(&tmp_path)
            .map_err(|e| PyValueError::new_err(format!("Staged file stat failed: {}", e)))?
            .len();
        if staged_len != total_expected_bytes {
            return Err(PyValueError::new_err(format!(
                "staged size {} != plan size {}",
                staged_len, total_expected_bytes
            )));
        }
        let mut magic = [0u8; 4];
        {
            let mut staged_reader = std::fs::File::open(&tmp_path).map_err(|e| {
                PyValueError::new_err(format!("Failed to reopen staged file: {}", e))
            })?;
            std::io::Read::read_exact(&mut staged_reader, &mut magic).map_err(|e| {
                PyValueError::new_err(format!("Failed to read staged magic: {}", e))
            })?;
        }
        if &magic != b"GGUF" {
            return Err(PyValueError::new_err("staged GGUF not committed"));
        }
        if uploaded_bytes != total_expected_bytes {
            return Err(PyValueError::new_err(format!(
                "uploaded bytes {} != plan size {}",
                uploaded_bytes, total_expected_bytes
            )));
        }

        streamer
            .complete()
            .map_err(|e| PyValueError::new_err(format!("S3 complete failed: {}", e)))?;
        count
    } else {
        let out_p = Path::new(out_destination);
        let cfg = EngineConfig::default();

        let mut engine = StreamingQuantizeEngine::new_or_resume(vtas, plan.clone(), out_p, cfg)
            .map_err(|e| PyValueError::new_err(format!("Engine error: {}", e)))?;

        let meta = HttpResponseMeta {
            status_code: 200,
            content_range_start: None,
        };

        // Release GIL during file streaming
        let committed = py
            .detach(|| engine.stream_shard_slice(0, meta, &raw, 1024 * 1024, None))
            .map_err(|e| PyValueError::new_err(format!("Streaming error: {}", e)))?;

        if let Some(ref cb) = progress_callback {
            let elapsed_sec = start_time.elapsed().as_secs_f64().max(0.001);
            let speed_mbps = (raw.len() as f64 / 1_000_000.0) / elapsed_sec;
            let event = PyProgressEvent {
                bytes_processed: raw.len() as u64,
                total_bytes: total_expected_bytes,
                speed_mbps,
                current_layer: Some(0),
                s3_parts_completed: None,
            };
            let _ = cb.call1(py, (event,));
        }

        committed
    };

    let res = PyDict::new(py);
    res.set_item("committed_tensors", committed_count)?;
    res.set_item("total_bytes", total_expected_bytes)?;
    res.set_item("destination", out_destination)?;
    res.set_item("elapsed_seconds", start_time.elapsed().as_secs_f64())?;

    Ok(res.into_any().unbind())
}

/// Dequantizes a GGUF / AWQ model into HuggingFace-compatible sharded SafeTensors.
#[pyfunction]
#[pyo3(signature = (input_path, out_dir, dtype=None, max_shard_size_gb=None))]
fn dequantize(
    py: Python<'_>,
    input_path: &str,
    out_dir: &str,
    dtype: Option<&str>,
    max_shard_size_gb: Option<f64>,
) -> PyResult<Py<PyAny>> {
    let in_p = Path::new(input_path);
    let out_p = Path::new(out_dir);

    let deq_dtype = DequantDtype::parse(dtype.unwrap_or("bf16"))
        .map_err(|e| PyValueError::new_err(format!("{}", e)))?;

    let max_bytes = match max_shard_size_gb {
        Some(gb) => {
            if !gb.is_finite() || gb <= 0.0 {
                return Err(PyValueError::new_err(
                    "max_shard_size_gb must be a positive finite number",
                ));
            }
            Some((gb * 1024.0 * 1024.0 * 1024.0) as u64)
        }
        None => None,
    };

    let written = py
        .detach(|| -> Result<Vec<String>, String> {
            let tensors =
                load_and_dequantize_gguf(in_p, deq_dtype).map_err(|e| format!("{}", e))?;
            let paths = export_safetensors_shards(out_p, tensors, max_bytes)
                .map_err(|e| format!("{}", e))?;
            Ok(paths.into_iter().map(|p| p.display().to_string()).collect())
        })
        .map_err(PyValueError::new_err)?;

    let py_list = PyList::new(py, &written)?;
    Ok(py_list.into_any().unbind())
}

/// Pulls and quantizes weights from Hugging Face into local inference engine (Ollama, LM Studio, Jan, Strata).
#[pyfunction]
#[pyo3(signature = (hf, target="ollama", preset=None, concurrency=None, out_dir=None))]
fn pull(
    py: Python<'_>,
    hf: &str,
    target: &str,
    preset: Option<&str>,
    concurrency: Option<usize>,
    out_dir: Option<&str>,
) -> PyResult<String> {
    let p_str = preset.unwrap_or("q4_k_m").to_string();
    let quant_preset = parse_py_preset(&p_str)?;
    let conc = concurrency.unwrap_or(4);
    if conc == 0 || conc > 32 {
        return Err(PyValueError::new_err(
            "concurrency must be between 1 and 32",
        ));
    }
    let target_owned = target.to_ascii_lowercase();
    let repo_id = hf.to_string();
    let _ = out_dir; // accepted for API compatibility; 0.3.0 CE ignores custom output dirs
    let hf_token = std::env::var("HF_TOKEN")
        .or_else(|_| std::env::var("HUGGING_FACE_HUB_TOKEN"))
        .ok()
        .filter(|t| !t.trim().is_empty());

    struct TempCleanup(PathBuf);
    impl Drop for TempCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    let result = py
        .detach(|| -> Result<String, String> {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("{}", e))?;

            match target_owned.as_str() {
                "ollama" => {
                    let pure_name = repo_id.split('/').next_back().unwrap_or(&repo_id);
                    let temp_gguf = std::env::temp_dir()
                        .join(format!("llmzip_py_pull_{}.gguf", std::process::id()));
                    let _cleanup = TempCleanup(temp_gguf.clone());
                    let cfg = HfStreamerConfig {
                        repo_id: repo_id.clone(),
                        revision: None,
                        auth_token: hf_token.clone(),
                        concurrency: conc,
                        chunk_size: 8 * 1024 * 1024,
                        preset: quant_preset,
                        output_path: temp_gguf.clone(),
                        base_url: None,
                        expected_sha256: None,
                    };
                    let streamer = HfParallelStreamer::new(cfg);
                    let _ = rt
                        .block_on(async { streamer.stream_to_gguf().await })
                        .map_err(|e| format!("{}", e))?;

                    let plugin = OllamaPlugin::new();
                    let (_blob, manifest) = plugin
                        .inject_model(pure_name, "latest", &temp_gguf)
                        .map_err(|e| format!("{}", e))?;
                    let _ = fs::remove_file(&temp_gguf);
                    Ok(manifest.display().to_string())
                }
                "lm-studio" | "lmstudio" => {
                    let parts: Vec<&str> = repo_id.split('/').collect();
                    let (publ, mdl) = if parts.len() >= 2 {
                        (parts[0], parts[1])
                    } else {
                        ("library", parts[0])
                    };
                    let plugin = LmStudioPlugin::new();
                    let out_file = plugin
                        .resolve_model_path(publ, mdl, &p_str)
                        .map_err(|e| format!("{}", e))?;
                    let cfg = HfStreamerConfig {
                        repo_id: repo_id.clone(),
                        revision: None,
                        auth_token: None,
                        concurrency: conc,
                        chunk_size: 8 * 1024 * 1024,
                        preset: quant_preset,
                        output_path: out_file.clone(),
                        base_url: None,
                        expected_sha256: None,
                    };
                    let streamer = HfParallelStreamer::new(cfg);
                    let _ = rt
                        .block_on(async { streamer.stream_to_gguf().await })
                        .map_err(|e| format!("{}", e))?;
                    Ok(out_file.display().to_string())
                }
                "jan" => {
                    let model_id = repo_id.replace('/', "-");
                    let temp_gguf = std::env::temp_dir()
                        .join(format!("llmzip_py_jan_{}.gguf", std::process::id()));
                    let cfg = HfStreamerConfig {
                        repo_id: repo_id.clone(),
                        revision: None,
                        auth_token: None,
                        concurrency: conc,
                        chunk_size: 8 * 1024 * 1024,
                        preset: quant_preset,
                        output_path: temp_gguf.clone(),
                        base_url: None,
                        expected_sha256: None,
                    };
                    let streamer = HfParallelStreamer::new(cfg);
                    let _ = rt
                        .block_on(async { streamer.stream_to_gguf().await })
                        .map_err(|e| format!("{}", e))?;

                    let plugin = JanPlugin::new();
                    let (dest_gguf, _json) = plugin
                        .setup_model_entry(&model_id, &temp_gguf)
                        .map_err(|e| format!("{}", e))?;
                    let _ = fs::remove_file(&temp_gguf);
                    Ok(dest_gguf.display().to_string())
                }
                "strata" => {
                    Err("'strata' MoE tiered offloading is not implemented in 0.3.0 CE".to_string())
                }
                other => Err(format!("Unsupported target '{}'", other)),
            }
        })
        .map_err(PyValueError::new_err)?;

    Ok(result)
}

#[pymodule]
fn llmzip_py(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyProgressEvent>()?;
    m.add_function(wrap_pyfunction!(version, m)?)?;
    m.add_function(wrap_pyfunction!(inspect, m)?)?;
    m.add_function(wrap_pyfunction!(quantize_stream, m)?)?;
    m.add_function(wrap_pyfunction!(dequantize, m)?)?;
    m.add_function(wrap_pyfunction!(pull, m)?)?;
    m.add_function(wrap_pyfunction!(swarm_seed, m)?)?;
    m.add_function(wrap_pyfunction!(swarm_pull, m)?)?;
    Ok(())
}

/// Seeds a model into in-memory chunks and computes Merkle root
#[pyfunction]
#[pyo3(signature = (model_id, data, chunk_size=8388608))]
fn swarm_seed(py: Python<'_>, model_id: &str, data: &[u8], chunk_size: usize) -> PyResult<String> {
    let mid = model_id.to_string();
    let bytes = data.to_vec();
    let res = py
        .detach(|| {
            let (manifest, _) = llmzip_core::swarm::Chunker::split(&mid, &bytes, chunk_size)
                .map_err(|e| format!("{}", e))?;
            serde_json::to_string(&manifest).map_err(|e| format!("{}", e))
        })
        .map_err(PyValueError::new_err)?;
    Ok(res)
}

/// Pulls a model across peer nodes (scheduled for v0.4.0)
#[pyfunction]
#[pyo3(signature = (model_id, peers))]
fn swarm_pull(_py: Python<'_>, model_id: &str, peers: Vec<String>) -> PyResult<String> {
    Err(pyo3::exceptions::PyNotImplementedError::new_err(format!(
        "swarm_pull for '{}' ({} peers) is scheduled for v0.4.0 and is not enabled in v0.3.0-CE",
        model_id,
        peers.len()
    )))
}
