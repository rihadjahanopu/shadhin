#![deny(unsafe_code)]

pub mod dict;
pub mod engine;
pub mod error;
pub mod layout;
pub mod phonetic;

pub use dict::{
    fold_bengali_key, Dict, DictCandidate, FST_MAGIC, MAX_LEVENSHTEIN_DISTANCE,
    MAX_LEVENSHTEIN_QUERY_BYTES, MAX_LEVENSHTEIN_STATES,
};
pub use engine::{
    Engine, EngineAction, EngineConfig, KeyCode, KeyEvent, Modifiers, MAX_CANDIDATES,
    MAX_RAW_BUFFER_LEN, MAX_RECENT_PICKS, MAX_SESSION_BIGRAMS, MAX_USER_WORDS,
};
pub use error::BanglaError;
pub use layout::LayoutKind;
pub use phonetic::PhoneticTransliterator;
