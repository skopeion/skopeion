use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::types::{HiddenTest, Manifest, Problem, Rubric, Submission, SubmissionMeta, TestMeta};

#[derive(thiserror::Error, Debug)]
pub enum ArchiveError {
  #[error("IO error: {0}")]
  Io(#[from] std::io::Error),
  #[error("Zip error: {0}")]
  Zip(#[from] zip::result::ZipError),
  #[error("TOML Parse error: {0}")]
  Toml(#[from] toml::de::Error),
  #[error("TOML Serialize error: {0}")]
  TomlSer(#[from] toml::ser::Error),
  #[error("Missing file: {0}")]
  MissingFile(String),
}

pub fn read_skp<P: AsRef<Path>>(path: P) -> Result<Problem, ArchiveError> {
  let file = File::open(path)?;
  let mut archive = ZipArchive::new(file)?;

  let manifest = read_toml_from_zip::<Manifest>(&mut archive, "manifest.toml")?;
  let description = read_string_from_zip(&mut archive, "description.md")?;
  let template = read_string_from_zip(&mut archive, "template.py")?;

  let rubric: Option<Rubric> = read_toml_opt_from_zip(&mut archive, "rubric.toml")?;

  let mut tests = Vec::new();
  let file_names: Vec<String> = archive.file_names().map(|s| s.to_string()).collect();

  for name in &file_names {
    if name.starts_with("tests/") && name.ends_with(".py") {
      let code = read_string_from_zip(&mut archive, name)?;
      let id = name
        .trim_start_matches("tests/")
        .trim_end_matches(".py")
        .to_string();

      let meta_name = format!("tests/{}.meta.toml", id);
      let meta: Option<TestMeta> = read_toml_opt_from_zip(&mut archive, &meta_name)?;

      tests.push(HiddenTest { id, code, meta });
    }
  }

  Ok(Problem {
    manifest,
    description,
    template,
    tests,
    rubric,
  })
}

pub fn write_skp<P: AsRef<Path>>(path: P, problem: &Problem) -> Result<(), ArchiveError> {
  let file = File::create(path)?;
  let mut zip = ZipWriter::new(file);
  let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

  zip.start_file("manifest.toml", options)?;
  let manifest_str = toml::to_string(&problem.manifest)?;
  zip.write_all(manifest_str.as_bytes())?;

  zip.start_file("description.md", options)?;
  zip.write_all(problem.description.as_bytes())?;

  zip.start_file("template.py", options)?;
  zip.write_all(problem.template.as_bytes())?;

  if let Some(rubric) = &problem.rubric {
    zip.start_file("rubric.toml", options)?;
    let rubric_str = toml::to_string(rubric)?;
    zip.write_all(rubric_str.as_bytes())?;
  }

  // Must sort or we create random order tests
  for test in &problem.tests {
    let test_name = format!("tests/{}.py", test.id);
    zip.start_file(test_name, options)?;
    zip.write_all(test.code.as_bytes())?;

    if let Some(meta) = &test.meta {
      let meta_name = format!("tests/{}.meta.toml", test.id);
      zip.start_file(meta_name, options)?;
      let meta_str = toml::to_string(meta)?;
      zip.write_all(meta_str.as_bytes())?;
    }
  }

  zip.finish()?;
  Ok(())
}

pub fn read_sks<P: AsRef<Path>>(path: P) -> Result<Submission, ArchiveError> {
  let file = File::open(path)?;
  let mut archive = ZipArchive::new(file)?;

  let meta = read_toml_from_zip::<SubmissionMeta>(&mut archive, "meta.toml")?;
  let solution = read_string_from_zip(&mut archive, "solution.py")?;

  Ok(Submission { meta, solution })
}

pub fn write_sks<P: AsRef<Path>>(path: P, submission: &Submission) -> Result<(), ArchiveError> {
  let file = File::create(path)?;
  let mut zip = ZipWriter::new(file);
  let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

  zip.start_file("meta.toml", options)?;
  let meta_str = toml::to_string(&submission.meta)?;
  zip.write_all(meta_str.as_bytes())?;

  zip.start_file("solution.py", options)?;
  zip.write_all(submission.solution.as_bytes())?;

  zip.finish()?;
  Ok(())
}

fn read_string_from_zip(
  archive: &mut ZipArchive<File>,
  name: &str,
) -> Result<String, ArchiveError> {
  let mut file = archive
    .by_name(name)
    .map_err(|_| ArchiveError::MissingFile(name.to_string()))?;
  let mut contents = String::new();
  file.read_to_string(&mut contents)?;
  Ok(contents)
}

fn read_toml_from_zip<T: serde::de::DeserializeOwned>(
  archive: &mut ZipArchive<File>,
  name: &str,
) -> Result<T, ArchiveError> {
  let contents = read_string_from_zip(archive, name)?;
  let item: T = toml::from_str(&contents)?;
  Ok(item)
}

fn read_toml_opt_from_zip<T: serde::de::DeserializeOwned>(
  archive: &mut ZipArchive<File>,
  name: &str,
) -> Result<Option<T>, ArchiveError> {
  match read_string_from_zip(archive, name) {
    Ok(contents) => {
      let item: T = toml::from_str(&contents)?;
      Ok(Some(item))
    }
    Err(ArchiveError::MissingFile(_)) => Ok(None),
    Err(e) => Err(e),
  }
}
