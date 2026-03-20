#[cfg(test)]
mod tests {
  use skopeion_core::archive::{read_skp, read_sks, write_skp, write_sks};
  use skopeion_core::db::run_migrations;
  use skopeion_core::types::{
    HiddenTest, Manifest, Problem, Rubric, RubricRule, Submission, SubmissionMeta, TestMeta,
  };
  use tempfile::tempdir;

  #[tokio::test]
  async fn test_migrations_run() {
    let db = libsql::Builder::new_local(":memory:")
      .build()
      .await
      .unwrap();
    let conn = db.connect().unwrap();
    let result: Result<(), Box<dyn std::error::Error>> = run_migrations(&conn).await;
    assert!(result.is_ok());

    // Ensure we can query
    let mut rows = conn
      .query("SELECT COUNT(*) FROM migrations", ())
      .await
      .unwrap();
    let row = rows.next().await.unwrap().unwrap();
    let count: i64 = row.get(0).unwrap();
    assert_eq!(count, 2); // 2 migrations
  }

  #[test]
  fn test_skp_roundtrip() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("problem.skp");

    let problem = Problem {
      manifest: Manifest {
        id: "test-1".into(),
        title: "Test Problem".into(),
        language: "python".into(),
        entry_point: "solve".into(),
        time_limit_ms: 1000,
        memory_limit_mb: 64,
        points: 100,
      },
      description: "# Hello".into(),
      template: "def solve(): pass".into(),
      rubric: Some(Rubric {
        rule: vec![RubricRule {
          test: "001".into(),
          points: 100,
        }],
      }),
      tests: vec![HiddenTest {
        id: "001".into(),
        code: "assert solve() == None".into(),
        meta: Some(TestMeta {
          label: Some("Test 1".into()),
          weight: Some(100),
        }),
      }],
    };

    write_skp(&file_path, &problem).unwrap();
    let read_back = read_skp(&file_path).unwrap();

    assert_eq!(read_back.manifest.id, "test-1");
    assert_eq!(read_back.tests.len(), 1);
    assert_eq!(read_back.tests[0].id, "001");
    assert_eq!(read_back.rubric.unwrap().rule[0].points, 100);
  }

  #[test]
  fn test_sks_roundtrip() {
    let dir = tempdir().unwrap();
    let file_path = dir.path().join("submission.sks");

    let submission = Submission {
      meta: SubmissionMeta {
        student_id: "s123".into(),
        problem_id: "test-1".into(),
        timestamp: 1234567890,
        language: "python".into(),
        app_version: "0.1.0".into(),
      },
      solution: "def solve(): return 42".into(),
    };

    write_sks(&file_path, &submission).unwrap();
    let read_back = read_sks(&file_path).unwrap();

    assert_eq!(read_back.meta.student_id, "s123");
    assert_eq!(read_back.solution, "def solve(): return 42");
  }
}
