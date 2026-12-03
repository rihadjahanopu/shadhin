use thiserror::Error;

/// Unified error type for `bangla-voice` pipeline stages.
#[derive(Debug, Error)]
pub enum VoiceError {
    #[error("Audio device or stream error: {0}")]
    Audio(String),

    #[error("Missing offline voice model file: {0}")]
    ModelMissing(String),

    #[error("Neural runtime unavailable: {0}")]
    RuntimeUnavailable(String),

    #[error("Model inference error: {0}")]
    Inference(String),

    #[error("Model integrity check failed (expected {expected}, got {actual})")]
    IntegrityMismatch { expected: String, actual: String },

    #[error("Invalid voice configuration or payload: {0}")]
    Config(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}
