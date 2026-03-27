pub mod error;

use error::{HarnessError, SandboxError};
use reqwest::blocking::get;
use sha2::{Digest, Sha256};
use skopeion_core::types::{ExecutionResult, TerminationReason};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Command;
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

pub fn init() -> Result<(), SandboxError> {
  init_python()?;
  init_zig()?;
  Ok(())
}

fn init_python() -> Result<(), SandboxError> {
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

fn get_zig_url_and_expected_dir() -> Option<(&'static str, &'static str)> {
  match (std::env::consts::OS, std::env::consts::ARCH) {
    ("linux", "x86_64") => Some((
      "https://ziglang.org/download/0.13.0/zig-linux-x86_64-0.13.0.tar.xz",
      "zig-linux-x86_64-0.13.0",
    )),
    ("linux", "aarch64") => Some((
      "https://ziglang.org/download/0.13.0/zig-linux-aarch64-0.13.0.tar.xz",
      "zig-linux-aarch64-0.13.0",
    )),
    ("macos", "x86_64") => Some((
      "https://ziglang.org/download/0.13.0/zig-macos-x86_64-0.13.0.tar.xz",
      "zig-macos-x86_64-0.13.0",
    )),
    ("macos", "aarch64") => Some((
      "https://ziglang.org/download/0.13.0/zig-macos-aarch64-0.13.0.tar.xz",
      "zig-macos-aarch64-0.13.0",
    )),
    ("windows", "x86_64") => Some((
      "https://ziglang.org/download/0.13.0/zig-windows-x86_64-0.13.0.zip",
      "zig-windows-x86_64-0.13.0",
    )),
    ("windows", "aarch64") => Some((
      "https://ziglang.org/download/0.13.0/zig-windows-aarch64-0.13.0.zip",
      "zig-windows-aarch64-0.13.0",
    )),
    _ => None,
  }
}

fn init_zig() -> Result<(), SandboxError> {
  let cache_dir = match dirs::cache_dir() {
    Some(dir) => dir.join("skopeion").join("zig-toolchain"),
    None => {
      return Err(SandboxError::Init(
        "Could not determine system cache directory".into(),
      ));
    }
  };

  fs::create_dir_all(&cache_dir).map_err(|e| SandboxError::Init(e.to_string()))?;

  let (url, expected_dir) = match get_zig_url_and_expected_dir() {
    Some(t) => t,
    None => {
      return Err(SandboxError::Init(format!(
        "Unsupported OS/ARCH for portable Zig: {} {}",
        std::env::consts::OS,
        std::env::consts::ARCH
      )));
    }
  };

  let zig_bin_name = if cfg!(windows) { "zig.exe" } else { "zig" };
  let expected_bin_path = cache_dir.join(expected_dir).join(zig_bin_name);

  if expected_bin_path.exists() {
    return Ok(());
  }

  let mut response =
    get(url).map_err(|e| SandboxError::Init(format!("Failed to download Zig: {}", e)))?;
  if !response.status().is_success() {
    return Err(SandboxError::Init(format!(
      "HTTP error {}",
      response.status()
    )));
  }

  let mut archive_bytes = Vec::new();
  response
    .read_to_end(&mut archive_bytes)
    .map_err(|e| SandboxError::Init(e.to_string()))?;

  if url.ends_with(".zip") {
    let reader = std::io::Cursor::new(archive_bytes);
    let mut zip = zip::ZipArchive::new(reader)
      .map_err(|e| SandboxError::Init(format!("Failed to read Zig zip: {}", e)))?;
    zip
      .extract(&cache_dir)
      .map_err(|e| SandboxError::Init(format!("Failed to extract Zig zip: {}", e)))?;
  } else if url.ends_with(".tar.xz") {
    let dec = xz2::read::XzDecoder::new(std::io::Cursor::new(archive_bytes));
    let mut tar = tar::Archive::new(dec);
    tar
      .unpack(&cache_dir)
      .map_err(|e| SandboxError::Init(format!("Failed to extract Zig tar.xz: {}", e)))?;
  } else {
    return Err(SandboxError::Init("Unknown Zig archive extension".into()));
  }

  if !expected_bin_path.exists() {
    return Err(SandboxError::Init(
      "Zig binary not found after extraction".into(),
    ));
  }

  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = fs::metadata(&expected_bin_path)
      .map_err(|e| SandboxError::Init(e.to_string()))?
      .permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&expected_bin_path, perms)
      .map_err(|e| SandboxError::Init(e.to_string()))?;
  }

  Ok(())
}

fn get_zig_bin() -> Option<PathBuf> {
  let cache_dir = dirs::cache_dir()?.join("skopeion").join("zig-toolchain");
  let (_, expected_dir) = get_zig_url_and_expected_dir()?;
  let zig_bin_name = if cfg!(windows) { "zig.exe" } else { "zig" };
  Some(cache_dir.join(expected_dir).join(zig_bin_name))
}

fn get_engine() -> &'static Engine {
  ENGINE.get_or_init(|| {
    let mut config = Config::new();
    config.cache_config_load_default().unwrap();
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

pub fn compose_harness(
  solution: &str,
  test_block: &str,
  entry_point: &str,
  language: &str,
) -> Result<String, HarnessError> {
  if language == "python" {
    if !solution.contains(&format!("def {}(", entry_point)) {
      return Err(HarnessError::MissingEntryPoint(entry_point.to_string()));
    }
  } else {
    let search_str = format!("{}(", entry_point);
    let search_str_space = format!("{} (", entry_point);
    if !solution.contains(&search_str) && !solution.contains(&search_str_space) {
      return Err(HarnessError::MissingEntryPoint(entry_point.to_string()));
    }
  }
  Ok(format!("{}\n\n{}", solution, test_block))
}

fn compile_to_wasm(code: &str, language: &str) -> anyhow::Result<(PathBuf, String)> {
  let temp_dir = std::env::temp_dir().join(format!("skopeion-compile-{}", uuid::Uuid::new_v4()));
  fs::create_dir_all(&temp_dir)?;

  let (ext, zig_cmd, target_args) = match language {
    "c" => ("c", "cc", vec!["-target", "wasm32-wasi"]),
    "cpp" => ("cpp", "c++", vec!["-target", "wasm32-wasi"]),
    "zig" => (
      "zig",
      "build-exe",
      vec!["-target", "wasm32-wasi", "-O", "ReleaseSafe", "-lc"],
    ),
    _ => {
      return Err(anyhow::anyhow!(
        "Unsupported language for compilation: {}",
        language
      ));
    }
  };

  let src_file = temp_dir.join(format!("source.{}", ext));
  let out_file = temp_dir.join("temp.wasm");

  fs::write(&src_file, code)?;

  let zig_bin = get_zig_bin().ok_or_else(|| anyhow::anyhow!("Failed to locate zig binary"))?;

  let (tx, rx) = std::sync::mpsc::channel();

  let mut cmd = Command::new(&zig_bin);
  cmd
    .arg(zig_cmd)
    .args(&target_args)
    .arg("-o")
    .arg(&out_file)
    .arg(&src_file)
    .current_dir(&temp_dir);

  thread::spawn(move || {
    let result = cmd.output();
    let _ = tx.send(result);
  });

  match rx.recv_timeout(Duration::from_secs(10)) {
    Ok(Ok(output)) => {
      let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
      if !output.status.success() {
        return Err(anyhow::anyhow!("Compilation failed:\n{}", stderr));
      }
      Ok((out_file, temp_dir.to_string_lossy().to_string()))
    }
    Ok(Err(e)) => Err(anyhow::anyhow!("Failed to spawn zig compile: {}", e)),
    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
      Err(anyhow::anyhow!("Compilation timeout (10s limit exceeded)"))
    }
    Err(_) => Err(anyhow::anyhow!("Compilation thread panicked")),
  }
}

pub fn execute(
  code: &str,
  time_limit_ms: u64,
  mem_limit_mb: u64,
  language: &str,
) -> ExecutionResult {
  let engine = get_engine();
  let mut is_temp_file = false;
  let mut clean_dir = None;

  let mut execute_inner = || -> anyhow::Result<ExecutionResult> {
    let wasm_file = if language == "python" {
      let cache_dir = dirs::cache_dir()
        .ok_or_else(|| anyhow::anyhow!("Could not determine system cache directory"))?
        .join("skopeion")
        .join("python-wasi");
      cache_dir.join("cpython-3.12.0-wasi.wasm")
    } else {
      let (out_wasm, tmp_str) =
        compile_to_wasm(code, language).map_err(|e| anyhow::anyhow!("COMPILATION_ERROR:{}", e))?;
      is_temp_file = true;
      clean_dir = Some(tmp_str);
      out_wasm
    };

    let module = Module::from_file(engine, &wasm_file)?;
    let mut linker = Linker::<SandboxState>::new(engine);
    preview1::add_to_linker_sync(&mut linker, |s: &mut SandboxState| &mut s.wasi)?;

    let stdout_pipe = MemoryOutputPipe::new(1024 * 1024 * 10);
    let stderr_pipe = MemoryOutputPipe::new(1024 * 1024 * 10);
    let stdin_pipe = MemoryInputPipe::new(if language == "python" {
      code.to_string()
    } else {
      String::new()
    });

    let mut wasi_builder = WasiCtxBuilder::new();
    wasi_builder
      .stdin(stdin_pipe.clone())
      .stdout(stdout_pipe.clone())
      .stderr(stderr_pipe.clone());

    if language == "python" {
      wasi_builder.args(&["python"]);
    } else {
      wasi_builder.args(&["main.wasm"]);
    }

    let wasi = wasi_builder.build_p1();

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

    if (termination == TerminationReason::Crash || termination == TerminationReason::Success)
      && stderr_str.contains("MemoryError")
    {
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

  let execution_res = match execute_inner() {
    Ok(res) => res,
    Err(e) => {
      let emsg = e.to_string();
      if emsg.starts_with("COMPILATION_ERROR:") {
        ExecutionResult {
          stdout: String::new(),
          stderr: emsg.replace("COMPILATION_ERROR:", ""),
          exit_code: -1,
          fuel_used: 0,
          peak_mem_kb: 0,
          termination: TerminationReason::CompilationFailed,
        }
      } else {
        ExecutionResult {
          stdout: String::new(),
          stderr: format!("Sandbox internal error: {}", e),
          exit_code: -1,
          fuel_used: 0,
          peak_mem_kb: 0,
          termination: TerminationReason::Crash,
        }
      }
    }
  };

  if is_temp_file {
    if let Some(d) = clean_dir {
      let _ = fs::remove_dir_all(d);
    }
  }

  execution_res
}
