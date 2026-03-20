use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn test_cli_end_to_end() {
  let dir = tempdir().unwrap();
  let bin_path = env!("CARGO_BIN_EXE_skopeion-cli");

  // 1. New Problem
  let status = Command::new(bin_path)
    .current_dir(dir.path())
    .arg("problem")
    .arg("new")
    .arg("--id")
    .arg("test-001")
    .arg("--title")
    .arg("Test Title")
    .status()
    .unwrap();
  assert!(status.success());
  let base = dir.path().join("test-001");
  assert!(base.exists());

  // 2. Add a hidden test
  fs::write(base.join("tests").join("001.py"), "assert solution() == 1").unwrap();

  // 3. Bundle Problem
  let out_file = dir.path().join("test-001.skp");
  let status = Command::new(bin_path)
    .current_dir(dir.path())
    .arg("problem")
    .arg("bundle")
    .arg(base.to_str().unwrap())
    .arg("--out")
    .arg(out_file.to_str().unwrap())
    .status()
    .unwrap();
  assert!(status.success());
  assert!(out_file.exists());

  // 4. Validate Problem
  let sol_file = dir.path().join("solution.py");
  fs::write(&sol_file, "def solution():\n    return 1\n").unwrap();
  let status = Command::new(bin_path)
    .current_dir(dir.path())
    .arg("problem")
    .arg("validate")
    .arg(out_file.to_str().unwrap())
    .arg("--solution")
    .arg(sol_file.to_str().unwrap())
    .status()
    .unwrap();
  assert!(status.success());
}
