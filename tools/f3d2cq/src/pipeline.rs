use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;
use serde_json::json;
use walkdir::WalkDir;

use crate::cadir::{ExtractedModel, parse_cadir, validate_unique_names};

const VH_CQ_TEMPLATE: &str = include_str!("../templates/vh_cq.py");
const MODEL_TEMPLATE: &str = include_str!("../templates/model.py");
const VALIDATE_TEMPLATE: &str = include_str!("../templates/cq_validate.py");

#[derive(Debug, Serialize)]
pub struct PipelineSummary {
    pub action: &'static str,
    pub inputs: usize,
    pub outputs: Vec<PathBuf>,
}

pub fn extract_with_cadmpeg(
    input: &Path,
    workdir: &Path,
    cadmpeg: &Path,
    force: bool,
) -> Result<PipelineSummary> {
    let f3d_files = collect_files(input, &["f3d"])?;
    if f3d_files.is_empty() {
        bail!("no .f3d files found under {}", input.display());
    }
    reject_duplicate_stems(&f3d_files)?;

    let step_dir = workdir.join("step");
    let cadir_dir = workdir.join("cadir");
    let report_dir = workdir.join("reports");
    let log_dir = workdir.join("logs");
    for directory in [&step_dir, &cadir_dir, &report_dir, &log_dir] {
        fs::create_dir_all(directory)
            .with_context(|| format!("cannot create {}", directory.display()))?;
    }

    let mut outputs = Vec::new();
    for source in &f3d_files {
        let name = source
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| anyhow!("{} has no UTF-8 file stem", source.display()))?;
        let step = step_dir.join(format!("{name}.step"));
        let cadir = cadir_dir.join(format!("{name}.cadir.json"));
        let convert_report = report_dir.join(format!("{name}.convert.report.json"));
        let convert_log = log_dir.join(format!("{name}.convert.log"));
        let dump_report = report_dir.join(format!("{name}.dump.report.json"));
        let dump_log = log_dir.join(format!("{name}.dump.log"));

        if force || !step.exists() {
            run_cadmpeg(
                cadmpeg,
                &[
                    "convert",
                    &path_string(source)?,
                    "-o",
                    &path_string(&step)?,
                    "--report",
                    &path_string(&convert_report)?,
                    "--force",
                ],
                &convert_log,
            )?;
        }
        if force || !cadir.exists() {
            run_cadmpeg(
                cadmpeg,
                &[
                    "dump",
                    &path_string(source)?,
                    "-o",
                    &path_string(&cadir)?,
                    "--report",
                    &path_string(&dump_report)?,
                    "--force",
                ],
                &dump_log,
            )?;
        }
        outputs.push(step);
        outputs.push(cadir);
    }

    Ok(PipelineSummary {
        action: "extract",
        inputs: f3d_files.len(),
        outputs,
    })
}

pub fn generate_cadquery(
    cadir_input: &Path,
    output_dir: &Path,
    force: bool,
) -> Result<PipelineSummary> {
    let cadir_files = collect_files(cadir_input, &["json"])?;
    let cadir_files: Vec<PathBuf> = cadir_files
        .into_iter()
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(".cadir.json"))
        })
        .collect();
    if cadir_files.is_empty() {
        bail!("no .cadir.json files found under {}", cadir_input.display());
    }
    reject_duplicate_cadir_stems(&cadir_files)?;
    fs::create_dir_all(output_dir)
        .with_context(|| format!("cannot create {}", output_dir.display()))?;

    write_generated_file(output_dir, "vh_cq.py", VH_CQ_TEMPLATE, force)?;
    write_generated_file(output_dir, "cq_validate.py", VALIDATE_TEMPLATE, force)?;

    let mut models = Vec::new();
    for cadir_file in &cadir_files {
        let name = cadir_file
            .file_name()
            .and_then(|stem| stem.to_str())
            .and_then(|stem| stem.strip_suffix(".cadir.json"))
            .ok_or_else(|| anyhow!("{} is not a UTF-8 .cadir.json file", cadir_file.display()))?;
        let text = fs::read_to_string(cadir_file)
            .with_context(|| format!("cannot read {}", cadir_file.display()))?;
        models.push(
            parse_cadir(name, &text)
                .with_context(|| format!("cannot parse {}", cadir_file.display()))?,
        );
    }
    validate_unique_names(&models)?;

    let mut outputs = vec![
        output_dir.join("vh_cq.py"),
        output_dir.join("cq_validate.py"),
    ];
    for model in &models {
        let script = render_model_script(model);
        let script_path = output_dir.join(format!("{}.py", model.name));
        write_generated_file(output_dir, &format!("{}.py", model.name), &script, force)?;
        let metadata = serde_json::to_string_pretty(model)?;
        write_generated_file(
            output_dir,
            &format!("{}.params.json", model.name),
            &metadata,
            force,
        )?;
        outputs.push(script_path);
    }

    Ok(PipelineSummary {
        action: "generate",
        inputs: cadir_files.len(),
        outputs,
    })
}

pub fn validate_generated(
    generated_dir: &Path,
    reference_root: &Path,
    python: &Path,
    report_path: Option<&Path>,
) -> Result<PipelineSummary> {
    let validator = generated_dir.join("cq_validate.py");
    if !validator.exists() {
        bail!("{} does not exist; run generate first", validator.display());
    }
    let scripts = collect_files(generated_dir, &["py"])?
        .into_iter()
        .filter(|path| {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            name != "vh_cq.py" && name != "cq_validate.py"
        })
        .collect::<Vec<_>>();
    if scripts.is_empty() {
        bail!(
            "no generated model scripts found in {}",
            generated_dir.display()
        );
    }
    let references = collect_files(reference_root, &["step", "stp"])?;
    let mut reference_by_stem = BTreeMap::new();
    for reference in references {
        let stem = reference
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| anyhow!("{} has no UTF-8 stem", reference.display()))?
            .to_owned();
        if reference_by_stem
            .insert(stem.clone(), reference.clone())
            .is_some()
        {
            bail!(
                "duplicate reference STEP stem {stem} under {}",
                reference_root.display()
            );
        }
    }

    let mut reports = Vec::new();
    let mut outputs = Vec::new();
    for script in &scripts {
        let stem = script
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| anyhow!("{} has no UTF-8 stem", script.display()))?;
        let reference = reference_by_stem.get(stem).ok_or_else(|| {
            anyhow!(
                "no reference STEP named {stem}.step under {}",
                reference_root.display()
            )
        })?;
        let output = Command::new(python)
            .arg(&validator)
            .arg("--module")
            .arg(script)
            .arg("--reference")
            .arg(reference)
            .output()
            .with_context(|| format!("failed to run {}", python.display()))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let report: serde_json::Value = serde_json::from_str(stdout.trim()).with_context(|| {
            format!(
                "validator did not write JSON for {}\nstdout:\n{stdout}\nstderr:\n{stderr}",
                script.display()
            )
        })?;
        let ok = report
            .get("ok")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if !output.status.success() || !ok {
            bail!(
                "validation failed for {}: {}",
                script.display(),
                serde_json::to_string_pretty(&report)?
            );
        }
        outputs.push(script.clone());
        reports.push(report);
    }

    let aggregate = json!({
        "ok": true,
        "models": reports,
        "count": reports.len(),
    });
    if let Some(path) = report_path {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        fs::write(path, serde_json::to_string_pretty(&aggregate)?)
            .with_context(|| format!("cannot write {}", path.display()))?;
    } else {
        println!("{}", serde_json::to_string_pretty(&aggregate)?);
    }

    Ok(PipelineSummary {
        action: "validate",
        inputs: scripts.len(),
        outputs,
    })
}

fn render_model_script(model: &ExtractedModel) -> String {
    let mut parameter_lines = String::new();
    for (key, value) in &model.parameters {
        parameter_lines.push_str(&format!(
            "    {:?}: {},\n",
            key,
            serde_json::to_string(value).expect("finite f64")
        ));
    }
    parameter_lines.push_str(&format!("    \"family\": {:?},\n", model.family));
    MODEL_TEMPLATE
        .replace("{{MODEL_NAME}}", &model.name)
        .replace("{{MODEL_NAME_PY}}", &format!("{:?}", model.name))
        .replace("{{FAMILY_PY}}", &format!("{:?}", model.family))
        .replace("{{PARAMETER_LINES}}", parameter_lines.trim_end())
}

fn write_generated_file(output_dir: &Path, name: &str, contents: &str, force: bool) -> Result<()> {
    let path = output_dir.join(name);
    if path.exists() && !force {
        bail!(
            "{} exists; pass --force to overwrite generated files",
            path.display()
        );
    }
    fs::write(&path, contents).with_context(|| format!("cannot write {}", path.display()))
}

fn collect_files(root: &Path, extensions: &[&str]) -> Result<Vec<PathBuf>> {
    if root.is_file() {
        return Ok(vec![root.to_path_buf()]);
    }
    if !root.exists() {
        bail!("{} does not exist", root.display());
    }
    let mut result = Vec::new();
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let extension = entry
            .path()
            .extension()
            .and_then(|extension| extension.to_str())
            .map(str::to_ascii_lowercase);
        if extension.is_some_and(|extension| extensions.iter().any(|wanted| *wanted == extension)) {
            result.push(entry.path().to_path_buf());
        }
    }
    result.sort();
    Ok(result)
}

fn reject_duplicate_stems(paths: &[PathBuf]) -> Result<()> {
    let mut stems = BTreeMap::new();
    for path in paths {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| anyhow!("{} has no UTF-8 stem", path.display()))?;
        if let Some(previous) = stems.insert(stem.to_owned(), path) {
            bail!(
                "duplicate input stem {stem}: {} and {}",
                previous.display(),
                path.display()
            );
        }
    }
    Ok(())
}

fn reject_duplicate_cadir_stems(paths: &[PathBuf]) -> Result<()> {
    let mut stems = BTreeMap::new();
    for path in paths {
        let name = path
            .file_name()
            .and_then(|stem| stem.to_str())
            .and_then(|stem| stem.strip_suffix(".cadir.json"))
            .ok_or_else(|| anyhow!("{} is not a UTF-8 .cadir.json file", path.display()))?;
        if let Some(previous) = stems.insert(name.to_owned(), path) {
            bail!(
                "duplicate CADIR stem {name}: {} and {}",
                previous.display(),
                path.display()
            );
        }
    }
    Ok(())
}

fn run_cadmpeg(cadmpeg: &Path, args: &[&str], log_path: &Path) -> Result<()> {
    let output = Command::new(cadmpeg).args(args).output().with_context(|| {
        format!(
            "failed to execute {}; install cadmpeg or pass --cadmpeg",
            cadmpeg.display()
        )
    })?;
    let log = format!(
        "$ {} {}\n\nstdout:\n{}\n\nstderr:\n{}\n",
        cadmpeg.display(),
        args.join(" "),
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    fs::write(log_path, log).with_context(|| format!("cannot write {}", log_path.display()))?;
    if !output.status.success() {
        bail!(
            "cadmpeg failed with status {}; see {}",
            output.status,
            log_path.display()
        );
    }
    Ok(())
}

fn path_string(path: &Path) -> Result<String> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| anyhow!("{} is not valid UTF-8", path.display()))
}
