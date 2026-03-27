use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use skopeion_core::types::{HiddenTest, Manifest, Problem, Rubric, TerminationReason, TestMeta};
use skopeion_sandbox::{compose_harness, execute, init};
use std::fs;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(name = "skopeion")]
#[command(about = "Skopeion CLI for problem authoring", long_about = None)]
struct Cli {
  /// The problem file (.skp) to open in student mode. Optional.
  pub file: Option<PathBuf>,

  #[command(subcommand)]
  command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
  /// Problem authoring commands
  Problem {
    #[command(subcommand)]
    action: ProblemAction,
  },
  /// Grade student submissions
  Grade {
    /// Submissions directory
    #[arg(long)]
    submissions: PathBuf,

    /// The problem .skp file
    #[arg(long)]
    problem: PathBuf,
  },
  /// Subcommands for the Model Context Protocol (MCP) server
  Mcp {
    /// Mode to run the MCP server in (student or teacher)
    #[arg(long)]
    mode: String,
  },
}

#[derive(Subcommand, Debug)]
enum ProblemAction {
  /// Scaffold a new problem directory
  New {
    /// The problem ID (e.g. ds-001)
    #[arg(long)]
    id: String,

    /// The problem title
    #[arg(long)]
    title: String,
  },
  /// Bundle a problem directory into a .skp file
  Bundle {
    /// The problem directory to bundle
    dir: PathBuf,

    /// The output .skp file path
    #[arg(long)]
    out: PathBuf,
  },
  /// Validate a problem .skp file against a reference solution
  Validate {
    /// The .skp file to validate
    file: PathBuf,

    /// A reference solution python file to test against the hidden tests
    #[arg(long)]
    solution: PathBuf,
  },
}

fn main() -> Result<()> {
  let cli = Cli::parse();
  match cli.command {
    Some(Commands::Problem { action }) => match action {
      ProblemAction::New { id, title } => problem_new(id, title),
      ProblemAction::Bundle { dir, out } => problem_bundle(dir, out),
      ProblemAction::Validate { file, solution } => problem_validate(file, solution),
    },
    Some(Commands::Grade {
      submissions: _,
      problem: _,
    }) => {
      // Stub for grading
      println!("Grading workflow stub");
      Ok(())
    }
    Some(Commands::Mcp { mode }) => {
      let rt = tokio::runtime::Runtime::new()?;
      rt.block_on(async { skopeion_mcp::run_mcp_server(&mode).await })
    }
    None => {
      skopeion_tui::run_tui(cli.file)?;
      Ok(())
    }
  }
}

fn problem_new(id: String, title: String) -> Result<()> {
  let base_dir = PathBuf::from(&id);
  fs::create_dir_all(&base_dir).context("Failed to create problem directory")?;

  let manifest = format!(
    r#"id = "{id}"
title = "{title}"
language = "python"
entry_point = "solution"
time_limit_ms = 5000
memory_limit_mb = 128
points = 100
"#
  );
  fs::write(base_dir.join("manifest.toml"), manifest)?;
  fs::write(
    base_dir.join("description.md"),
    "# Problem Description\n\nWrite your problem statement here.",
  )?;
  fs::write(base_dir.join("template.py"), "def solution():\n    pass\n")?;

  fs::create_dir_all(base_dir.join("tests"))?;

  println!("Created new problem scaffold at {}", base_dir.display());
  Ok(())
}

fn problem_bundle(dir: PathBuf, out: PathBuf) -> Result<()> {
  let manifest_str =
    fs::read_to_string(dir.join("manifest.toml")).context("Failed to read manifest.toml")?;
  let manifest: Manifest =
    toml::from_str(&manifest_str).context("Failed to parse manifest.toml")?;

  let description =
    fs::read_to_string(dir.join("description.md")).context("Failed to read description.md")?;
  let template =
    fs::read_to_string(dir.join("template.py")).context("Failed to read template.py")?;

  let rubric_path = dir.join("rubric.toml");
  let rubric: Option<Rubric> = if rubric_path.exists() {
    let content = fs::read_to_string(&rubric_path)?;
    Some(toml::from_str(&content)?)
  } else {
    None
  };

  let tests_dir = dir.join("tests");
  let mut tests = Vec::new();

  if tests_dir.exists() {
    for entry in fs::read_dir(&tests_dir)? {
      let entry = entry?;
      let path = entry.path();
      if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("py") {
        let code = fs::read_to_string(&path)?;
        let file_stem = path
          .file_stem()
          .context("Expected file_stem for .py file")?
          .to_string_lossy();
        let id = file_stem.to_string();

        let meta_path = tests_dir.join(format!("{}.meta.toml", file_stem));
        let meta: Option<TestMeta> = if meta_path.exists() {
          let content = fs::read_to_string(&meta_path)?;
          Some(toml::from_str(&content)?)
        } else {
          None
        };

        tests.push(HiddenTest { id, code, meta });
      }
    }
  }

  tests.sort_by(|a, b| a.id.cmp(&b.id));

  // Weight resolution logic
  let total_points = manifest.points;
  let mut assigned_weights: std::collections::HashMap<String, u32> =
    std::collections::HashMap::new();
  let mut tests_needing_default_weight = Vec::new();

  for test in &tests {
    let test_name = test.id.clone();

    let mut assigned = false;

    if let Some(m) = &test.meta {
      if let Some(w) = m.weight {
        assigned_weights.insert(test_name.clone(), w);
        assigned = true;
      }
    }

    if !assigned {
      if let Some(r) = &rubric {
        if let Some(rule) = r.rule.iter().find(|rule| rule.test == test_name) {
          assigned_weights.insert(test_name.clone(), rule.points);
          assigned = true;
        }
      }
    }

    if !assigned {
      tests_needing_default_weight.push(test_name);
    }
  }

  let sum_assigned: u32 = assigned_weights.values().sum();

  if tests_needing_default_weight.is_empty() {
    if sum_assigned != total_points {
      anyhow::bail!(
        "Total points in manifest ({}) != Sum of assigned test weights ({})",
        total_points,
        sum_assigned
      );
    }
  } else {
    if sum_assigned > total_points {
      anyhow::bail!(
        "Sum of explicitly assigned weights ({}) exceeds total points ({})",
        sum_assigned,
        total_points
      );
    }
    let remaining_points = total_points - sum_assigned;
    if !remaining_points.is_multiple_of(tests_needing_default_weight.len() as u32) {
      anyhow::bail!(
        "Remaining points ({}) cannot be equally distributed among the {} tests needing default weight",
        remaining_points,
        tests_needing_default_weight.len()
      );
    }
  }

  let problem = Problem {
    manifest,
    description,
    template,
    tests,
    rubric,
  };

  skopeion_core::archive::write_skp(&out, &problem).context("Failed to write .skp file")?;

  println!(
    "Successfully bundled {} into {}",
    dir.display(),
    out.display()
  );
  Ok(())
}

fn problem_validate(file: PathBuf, solution_path: PathBuf) -> Result<()> {
  let problem = skopeion_core::archive::read_skp(&file).context("Failed to read .skp file")?;
  let ref_code = fs::read_to_string(&solution_path).context("Failed to read reference solution")?;

  init().context("Failed to initialize sandbox")?;

  println!(
    "Validating reference solution against {} tests...",
    problem.tests.len()
  );
  let mut all_passed = true;

  for test in &problem.tests {
    let code = compose_harness(
      &ref_code,
      &test.code,
      &problem.manifest.entry_point,
      &problem.manifest.language,
    )
    .context("Failed to compose harness")?;

    let result = execute(
      &code,
      problem.manifest.time_limit_ms,
      problem.manifest.memory_limit_mb,
      &problem.manifest.language,
    );

    print!("Test {}: ", test.id);
    match result.termination {
      TerminationReason::Success => {
        if result.exit_code == 0 {
          println!("PASS ({} fuel)", result.fuel_used);
        } else {
          println!(
            "FAIL (exit code {})\nstderr: {}",
            result.exit_code, result.stderr
          );
          all_passed = false;
        }
      }
      TerminationReason::Timeout => {
        println!("TIMEOUT");
        all_passed = false;
      }
      TerminationReason::OutOfMemory => {
        println!("OOM");
        all_passed = false;
      }
      TerminationReason::Crash => {
        println!("CRASH");
        all_passed = false;
      }
      TerminationReason::CompilationFailed => {
        println!("COMPILATION_FAILED");
        all_passed = false;
      }
    }
  }

  if all_passed {
    println!("All tests passed successfully.");
    Ok(())
  } else {
    anyhow::bail!("Validation failed: one or more tests did not pass.");
  }
}
