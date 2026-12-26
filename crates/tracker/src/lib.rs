//! Hand tracking pipeline: ONNX palm detection + 21-point hand landmark regression.

use std::sync::{Arc, OnceLock};
use thiserror::Error;

pub mod crop;
pub mod hand_tracker;
pub mod landmark;
pub mod palm_detector;
pub mod types;

pub use hand_tracker::HandTracker;
pub use landmark::LandmarkDetector;
pub use palm_detector::PalmDetector;
pub use types::*;

static ORT_ENV: OnceLock<Arc<ort::environment::Environment>> = OnceLock::new();

/// Retrieve or initialize the single shared ONNX Runtime environment for the process.
pub fn get_or_init_ort_env() -> Result<Arc<ort::environment::Environment>, TrackerError> {
    if let Some(env) = ORT_ENV.get() {
        return Ok(env.clone());
    }
    let env = Arc::new(
        ort::init()
            .with_name("handdesk_env")
            .build()
            .map_err(|e| TrackerError::OrtError(e.to_string()))?,
    );
    let _ = ORT_ENV.set(env.clone());
    Ok(env)
}

#[derive(Debug, Error)]
pub enum TrackerError {
    #[error("ONNX Runtime error: {0}")]
    OrtError(String),
    #[error("Model file not found: {0}")]
    ModelNotFound(String),
    #[error("Image processing error: {0}")]
    ImageError(String),
    #[error("Inference failure: {0}")]
    InferenceFailed(String),
}

/// Build an ONNX session for a model file. On Windows, tries the
/// DirectML execution provider first and falls back to CPU; elsewhere
/// (tests/CI) uses CPU directly, since DirectML is Windows-only.
pub fn build_session(path: &std::path::Path, label: &str) -> Result<ort::session::Session, TrackerError> {
    let env = get_or_init_ort_env()?;
    #[cfg(windows)]
    {
        match ort::session::Session::builder(&env)
            .map_err(|e| TrackerError::OrtError(e.to_string()))?
            .with_execution_providers([ort::ep::DirectML::default().build()])
            .map_err(|e| TrackerError::OrtError(e.to_string()))?
            .commit_from_file(path)
        {
            Ok(session) => {
                tracing::info!("{label} loaded with DirectML hardware acceleration");
                return Ok(session);
            }
            Err(e) => {
                tracing::warn!("DirectML failed ({e}), loading {label} with CPU provider");
            }
        }
    }
    ort::session::Session::builder(&env)
        .map_err(|e| TrackerError::OrtError(e.to_string()))?
        .commit_from_file(path)
        .map_err(|e| TrackerError::OrtError(e.to_string()))
}
