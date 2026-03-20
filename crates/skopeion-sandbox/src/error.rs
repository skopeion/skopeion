use thiserror::Error;

#[derive(Debug, Error)]
pub enum SandboxError {
  #[error("Failed to initialize sandbox environment: {0}")]
  Init(String),
  #[error("Failed to execute: {0}")]
  Execution(String),
  #[error("Harness error: {0}")]
  Harness(#[from] HarnessError),
}

#[derive(Debug, Error)]
pub enum HarnessError {
  #[error("Missing entry point: '{0}' not found in the solution code")]
  MissingEntryPoint(String),
}
