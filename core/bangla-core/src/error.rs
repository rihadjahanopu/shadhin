use thiserror::Error;

#[derive(Debug, Error)]
pub enum BanglaError {
    #[error("I/O error while reading dictionary: {0}")]
    Io(#[from] std::io::Error),

    #[error("invalid dictionary format: {0}")]
    InvalidDictionary(&'static str),

    #[error("FST error: {0}")]
    Fst(#[from] fst::Error),
}
