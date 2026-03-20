pub mod error;

use error::{HarnessError, SandboxError};
use reqwest::blocking::get;
use sha2::{Digest, Sha256};
use skopeion_core::types::{ExecutionResult, TerminationReason};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;
use wasmtime::{Config, Engine, Linker, Module, ResourceLimiter, Store, Trap};
use wasmtime_wasi::WasiCtxBuilder;
use wasmtime_wasi::pipe::{MemoryInputPipe, MemoryOutputPipe};
use wasmtime_wasi::preview1::{self, WasiP1Ctx};

const CPYTHON_WASI_URL: &str = "https://github.com/vmware-labs/webassembly-language-runtimes/releases/download/python%2F3.12.0%2B20231211-040d5a6/python-3.12.0.wasm";
const CPYTHON_WASI_SHA256: &str =
  "e5dc5a398b07b54ea8fdb503bf68fb583d533f10ec3f930963e02b9505f7a763";

static ENGINE: OnceLock<Engine> = OnceLock::new();

/// Initializes the sandbox by downloading and caching the CPython WASI binary.
/// Validates the downloaded file against a known SHA256 checksum.
pub fn init() -> Result<(), SandboxError> {
  let cache_dir = match dirs::cache_dir() {
    Some(dir) => dir.join("skopeion").join("python-wasi"),
    None => {
      return Err(SandboxError::Init(
        "Could not determine system cache directory".into(),
      ));
    }
  };

  fs::create_dir_all(&cache_dir).map_err(|e| SandboxError::Init(e.to_string()))?;

  let wasm_file = cache_dir.join("cpython-3.12.0-wasi.wasm");

  let should_download = if wasm_file.exists() {
    let mut file = File::open(&wasm_file).map_err(|e| SandboxError::Init(e.to_string()))?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(|e| SandboxError::Init(e.to_string()))?;
    let hash = hex::encode(hasher.finalize());
    hash != CPYTHON_WASI_SHA256
  } else {
    true
  };

  if should_download {
    let mut response = get(CPYTHON_WASI_URL)
      .map_err(|e| SandboxError::Init(format!("Failed to download: {}", e)))?;

    if !response.status().is_success() {
      return Err(SandboxError::Init(format!(
        "HTTP error {}",
        response.status()
      )));
    }

    let mut temp_file = File::create(&wasm_file).map_err(|e| SandboxError::Init(e.to_string()))?;
    let mut buffer = Vec::new();
    response
      .read_to_end(&mut buffer)
      .map_err(|e| SandboxError::Init(e.to_string()))?;

    let mut hasher = Sha256::new();
    hasher.update(&buffer);
    let hash = hex::encode(hasher.finalize());

    if hash != CPYTHON_WASI_SHA256 {
      return Err(SandboxError::Init(
        "Checksum mismatch for downloaded Python WASI binary".into(),
      ));
    }

    temp_file
      .write_all(&buffer)
      .map_err(|e| SandboxError::Init(e.to_string()))?;
  }

  Ok(())
}

fn get_engine() -> &'static Engine {
  ENGINE.get_or_init(|| {
    let mut config = Config::new();
    config.epoch_interruption(true);
    config.consume_fuel(true);
    let engine = Engine::new(&config).expect("Failed to create Wasmtime Engine");

    let engine_clone = engine.clone();
    thread::spawn(move || {
      loop {
        thread::sleep(Duration::from_millis(1));
        engine_clone.increment_epoch();
      }
    });

    engine
  })
}

struct MemoryLimiter {
  limit_bytes: usize,
  peak_bytes: Arc<AtomicUsize>,
}

impl ResourceLimiter for MemoryLimiter {
  fn memory_growing(
    &mut self,
    _current: usize,
    desired: usize,
    _maximum: Option<usize>,
  ) -> Result<bool, anyhow::Error> {
    if desired > self.limit_bytes {
      return Ok(false);
    }
    let peak = self.peak_bytes.load(Ordering::Relaxed);
    if desired > peak {
      self.peak_bytes.store(desired, Ordering::Relaxed);
    }
    Ok(true)
  }

  fn table_growing(
    &mut self,
    _current: u32,
    _desired: u32,
    _maximum: Option<u32>,
  ) -> Result<bool, anyhow::Error> {
    Ok(true)
  }
}

struct SandboxState {
  wasi: WasiP1Ctx,
  limiter: MemoryLimiter,
}

/// Composes a test harness by concatenating the student's solution with a test block.
/// Statically verifies that the solution contains the required entry point function.
pub fn compose_harness(
  solution: &str,
  test_block: &str,
  entry_point: &str,
) -> Result<String, HarnessError> {
  if !solution.contains(&format!("def {}(", entry_point)) {
    return Err(HarnessError::MissingEntryPoint(entry_point.to_string()));
  }
  Ok(format!("{}\n\n{}", solution, test_block))
}

/// Executes the given Python code in a secure Wasmtime/WASI sandbox.
/// Enforces wall-clock timeout (`time_limit_ms`) and memory peak caps (`mem_limit_mb`).
/// Returns an `ExecutionResult` summarizing the sandbox execution metrics and termination reason.
pub fn execute(code: &str, time_limit_ms: u64, mem_limit_mb: u64) -> ExecutionResult {
  let engine = get_engine();
  let cache_dir = match dirs::cache_dir() {
    Some(dir) => dir.join("skopeion").join("python-wasi"),
    None => {
      return ExecutionResult {
        stdout: String::new(),
        stderr: "Sandbox internal error: Could not determine system cache directory".to_string(),
        exit_code: -1,
        fuel_used: 0,
        peak_mem_kb: 0,
        termination: TerminationReason::Crash,
      };
    }
  };
  let wasm_file = cache_dir.join("cpython-3.12.0-wasi.wasm");

  let compile_or_eval = || -> anyhow::Result<ExecutionResult> {
    let module = Module::from_file(engine, &wasm_file)?;

    let mut linker = Linker::<SandboxState>::new(engine);
    preview1::add_to_linker_sync(&mut linker, |s: &mut SandboxState| &mut s.wasi)?;

    let stdout_pipe = MemoryOutputPipe::new(1024 * 1024 * 10);
    let stderr_pipe = MemoryOutputPipe::new(1024 * 1024 * 10);
    let stdin_pipe = MemoryInputPipe::new(code.to_string());

    let wasi = WasiCtxBuilder::new()
      .stdin(stdin_pipe.clone())
      .stdout(stdout_pipe.clone())
      .stderr(stderr_pipe.clone())
      .args(&["python"])
      .build_p1();

    let peak_bytes = Arc::new(AtomicUsize::new(0));
    let limiter = MemoryLimiter {
      limit_bytes: (mem_limit_mb as usize).saturating_mul(1024 * 1024),
      peak_bytes: peak_bytes.clone(),
    };

    let state = SandboxState { wasi, limiter };
    let mut store = Store::new(engine, state);

    store.limiter(|s: &mut SandboxState| &mut s.limiter);
    store.set_epoch_deadline(time_limit_ms);
    store.set_fuel(u64::MAX)?;

    let instance = linker.instantiate(&mut store, &module)?;
    let start = instance.get_typed_func::<(), ()>(&mut store, "_start")?;

    let mut termination = TerminationReason::Success;
    let mut exit_code = 0;

    let result = start.call(&mut store, ());
    if let Err(e) = result {
      if let Some(trap) = e.downcast_ref::<Trap>() {
        if *trap == Trap::Interrupt {
          termination = TerminationReason::Timeout;
        } else if *trap == Trap::OutOfFuel || *trap == Trap::MemoryOutOfBounds {
          termination = TerminationReason::OutOfMemory;
        } else {
          termination = TerminationReason::Crash;
          exit_code = -1;
        }
      } else if let Some(exit) = e.downcast_ref::<wasmtime_wasi::I32Exit>() {
        exit_code = exit.0;
        if exit_code != 0 {
          termination = TerminationReason::Crash;
        }
      } else {
        let s = e.to_string();
        if s.contains("memory trap")
          || s.contains("allocation failed")
          || s.contains("memory minimum size")
        {
          termination = TerminationReason::OutOfMemory;
        } else {
          termination = TerminationReason::Crash;
          exit_code = -1;
        }
      }
    }

    let fuel_used = u64::MAX.saturating_sub(store.get_fuel().unwrap_or(0));
    let peak_mem_kb = (peak_bytes.load(Ordering::Relaxed) / 1024) as u64;
    let stderr_str = String::from_utf8_lossy(&stderr_pipe.contents()).into_owned();

    if termination == TerminationReason::Crash && stderr_str.contains("MemoryError") {
      termination = TerminationReason::OutOfMemory;
    }

    Ok(ExecutionResult {
      stdout: String::from_utf8_lossy(&stdout_pipe.contents()).into_owned(),
      stderr: stderr_str,
      exit_code,
      fuel_used,
      peak_mem_kb,
      termination,
    })
  };

  match compile_or_eval() {
    Ok(res) => res,
    Err(e) => ExecutionResult {
      stdout: String::new(),
      stderr: format!("Sandbox internal error: {}", e),
      exit_code: -1,
      fuel_used: 0,
      peak_mem_kb: 0,
      termination: TerminationReason::Crash,
    },
  }
}