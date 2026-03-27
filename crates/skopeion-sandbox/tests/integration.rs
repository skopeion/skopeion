use skopeion_core::types::TerminationReason;
use skopeion_sandbox::{execute, init};

#[test]
fn test_sandbox_known_correct_python() {
  init().expect("Failed to initialize sandbox");
  let code = r#"
print("Hello from WASI Python!")
print("Calculation:", 6 * 7)
"#;
  let res = execute(code, 5000, 50, "python"); // 5000ms, 50MB
  assert_eq!(res.termination, TerminationReason::Success);
  assert_eq!(res.exit_code, 0);
  assert!(res.stdout.contains("Hello from WASI Python!"));
  assert!(res.stdout.contains("Calculation: 42"));
}

#[test]
fn test_sandbox_syntax_error() {
  init().unwrap();
  let code = "print('Hello world'";
  let res = execute(code, 5000, 50, "python");
  assert_eq!(res.termination, TerminationReason::Success);
  assert!(res.exit_code != 0);
  assert!(res.stderr.contains("SyntaxError"));
}

#[test]
fn test_sandbox_infinite_loop_times_out() {
  init().unwrap();
  let code = r#"
while True:
    pass
"#;
  let res = execute(code, 50, 50, "python"); // 50ms, 50MB
  assert_eq!(res.termination, TerminationReason::Timeout);
}

#[test]
fn test_sandbox_large_allocation_hits_oom() {
  init().unwrap();
  let code = r#"
arr = []
while True:
    arr.append("A" * 10**6)
"#;
  let res = execute(code, 5000, 20, "python"); // 5000ms, 20MB
  assert_eq!(res.termination, TerminationReason::OutOfMemory);
}
