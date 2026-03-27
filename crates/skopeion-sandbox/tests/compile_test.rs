use skopeion_core::types::TerminationReason;
use skopeion_sandbox::{compose_harness, execute, init};

#[test]
fn test_sandbox_compile_c() {
  init().expect("Failed to initialize sandbox");
  let code = "int solution(int x) { return x + 1; }";
  let test_block = "
  #include <stdio.h>
  #include <stdlib.h>
  
  int solution(int x);
  
  int main() {
    if (solution(1) != 2) return 1;
    printf(\"All C tests passed\\n\");
    return 0;
  }
  ";
  let harness = compose_harness(code, test_block, "solution", "c").unwrap();
  let res = execute(&harness, 5000, 50, "c");
  assert_eq!(res.termination, TerminationReason::Success);
  assert_eq!(res.exit_code, 0);
  assert!(res.stdout.contains("All C tests passed"));
}
