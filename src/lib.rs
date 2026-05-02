pub mod app;
pub mod cli;
pub mod config_parser;
pub mod expr;
pub mod follow;
pub mod log_parser;
pub mod processor;
pub mod table;

use std::error::Error;
use std::fmt::{Display, Formatter};

pub type NgxResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

#[derive(Debug)]
pub struct NgxtopError(String);

impl NgxtopError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl Display for NgxtopError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for NgxtopError {}

pub fn boxed_error(message: impl Into<String>) -> Box<dyn Error + Send + Sync> {
    Box::new(NgxtopError::new(message))
}

pub use app::run;
