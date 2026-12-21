//! ONNX Runtime environment + session construction (CPU by default, GPU opt-in).

use std::path::Path;
use std::sync::OnceLock;

use anyhow::{anyhow, Result};
use ort::environment::Environment;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Device {
    #[default]
    Cpu,
    /// Best available GPU provider compiled into this build (CUDA / DirectML / CoreML).
    Gpu,
}

/// Which accelerators this binary was compiled with.
pub fn gpu_backends() -> Vec<&'static str> {
    let mut v = Vec::new();
    if cfg!(feature = "cuda") {
        v.push("cuda");
    }
    if cfg!(feature = "directml") {
        v.push("directml");
    }
    if cfg!(feature = "coreml") {
        v.push("coreml");
    }
    v
}

fn env() -> Result<&'static Environment> {
    static ENV: OnceLock<Environment> = OnceLock::new();
    if let Some(e) = ENV.get() {
        return Ok(e);
    }
    let e = ort::init().with_name("photocore").build().map_err(|e| anyhow!("onnxruntime init: {e}"))?;
    Ok(ENV.get_or_init(|| e))
}

pub fn session(path: &Path, device: Device, threads: usize) -> Result<Session> {
    let mut b = Session::builder(env()?)
        .map_err(|e| anyhow!("{e}"))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| anyhow!("{e}"))?
        .with_intra_threads(threads.max(1))
        .map_err(|e| anyhow!("{e}"))?;
    if device == Device::Gpu {
        #[allow(unused_mut)]
        let mut eps: Vec<ort::ep::ExecutionProviderDispatch> = Vec::new();
        #[cfg(feature = "cuda")]
        eps.push(ort::ep::CUDA::default().build());
        #[cfg(feature = "directml")]
        eps.push(ort::ep::DirectML::default().build());
        #[cfg(feature = "coreml")]
        eps.push(ort::ep::CoreML::default().build());
        if !eps.is_empty() {
            // EPs that fail to register silently fall back to CPU.
            b = b.with_execution_providers(eps).map_err(|e| anyhow!("{e}"))?;
        }
    }
    b.commit_from_file(path).map_err(|e| anyhow!("load model {}: {e}", path.display()))
}

pub fn default_threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
}

/// Run a single-input model and return the first output as (shape, data).
pub fn run1(sess: &mut Session, input: &str, shape: Vec<usize>, data: Vec<f32>) -> Result<Vec<(Vec<usize>, Vec<f32>)>> {
    let t = ort::value::Tensor::from_array((shape, data.into_boxed_slice())).map_err(|e| anyhow!("{e}"))?;
    let outs = sess.run(ort::inputs![input => t]).map_err(|e| anyhow!("inference: {e}"))?;
    let mut res = Vec::new();
    for (_, v) in outs.iter() {
        let (s, d) = v.try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
        res.push((s.iter().map(|&x| x as usize).collect(), d.to_vec()));
    }
    Ok(res)
}
