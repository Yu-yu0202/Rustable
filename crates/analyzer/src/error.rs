//! Defines the error types for the [`Analyzer`](crate::analyzer::Analyzer).

use thiserror::Error;

/// An error that can occur during analysis.
#[derive(Copy, Clone, PartialEq, Eq, Error, Debug)]
pub enum AnalyzerError {
    /// The analysis is cancelled.
    #[error("analysis was cancelled")]
    Cancelled,

    /// An invalid byte offset to the analyzer.
    #[error("invalid byte offset: {0}")]
    InvalidOffset(u32),
}
