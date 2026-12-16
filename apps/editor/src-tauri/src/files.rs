//! Revision-checked local project storage. Keep incomplete files out of the library.
use noesis_core::{Diagnostic, Result, ensure, ledger::sha, project};
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

const LIMIT: usize = 32 * 1024 * 1024;
fn valid(name: &str) -> bool {
    name.strip_suffix(".noesis.json").is_some_and(|stem| {
        !stem.is_empty()
            && stem.len() <= 80
            && !stem.starts_with('.')
            && stem.trim() == stem
            && stem
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c))
    })
}
fn io(e: std::io::Error) -> Diagnostic {
    Diagnostic::new(
        "project",
        format!("Project file unavailable ({e}). Refresh the library or save a copy."),
    )
}
fn read(path: &Path) -> Result<Vec<u8>> {
    ensure(
        path.symlink_metadata().map_err(io)?.is_file(),
        "Expected a regular project file",
    )?;
    let mut data = Vec::new();
    File::open(path)
        .map_err(io)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut data)
        .map_err(io)?;
    ensure(data.len() <= LIMIT, "Project exceeds 32 MiB")?;
    Ok(data)
}
fn validate(value: &Value) -> Result<()> {
    project::dispatch("projectValidate", &json!({"project":value}))?;
    Ok(())
}
pub fn operate(root: &Path, op: &str, input: &Value) -> Result<Value> {
    fs::create_dir_all(root).map_err(io)?;
    ensure(
        root.symlink_metadata().map_err(io)?.is_dir(),
        "Expected a project directory",
    )?;
    if op == "projectFiles" {
        let mut files = Vec::new();
        for entry in fs::read_dir(root).map_err(io)? {
            let entry = entry.map_err(io)?;
            if entry.file_type().map_err(io)?.is_file()
                && let Ok(name) = entry.file_name().into_string()
                && valid(&name)
            {
                files.push(name);
            }
        }
        files.sort();
        return Ok(json!({"directory":root,"files":files}));
    }
    let file = input["file"].as_str().unwrap_or_default();
    ensure(
        valid(file),
        "Choose a plain file name ending in .noesis.json",
    )?;
    let path = root.join(file);
    if op == "projectOpen" {
        let data = read(&path)?;
        let project: Value = serde_json::from_slice(&data)
            .map_err(|e| Diagnostic::new("project", format!("Invalid JSON · {e}")))?;
        validate(&project)?;
        return Ok(json!({"file":file,"revision":sha(data),"project":project}));
    }
    ensure(op == "projectSave", "Unknown file operation")?;
    validate(&input["project"])?;
    let mut data =
        serde_json::to_vec_pretty(&input["project"]).map_err(|e| Diagnostic::new("project", e))?;
    data.push(b'\n');
    ensure(data.len() <= LIMIT, "Project exceeds 32 MiB")?;
    let mut tmp = NamedTempFile::new_in(root).map_err(io)?;
    tmp.write_all(&data).map_err(io)?;
    tmp.as_file().sync_all().map_err(io)?;
    // Serialize the revision check and rename across cooperating editor processes.
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join(".save.lock"))
        .map_err(io)?;
    lock.lock().map_err(io)?;
    if let Some(rev) = input.get("revision") {
        ensure(
            rev == &sha(read(&path)?),
            "File changed on disk. Reopen or save a copy.",
        )?;
        tmp.persist(&path).map_err(|e| io(e.error))?;
    } else {
        tmp.persist_noclobber(&path).map_err(|e| io(e.error))?;
    }
    #[cfg(unix)]
    File::open(root).and_then(|d| d.sync_all()).map_err(io)?;
    Ok(json!({"file":file,"revision":sha(data)}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revisions_conflicts_and_interruption() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let file = "Test lab.noesis.json";
        let path = root.join(file);
        let project = noesis_core::authoring::dispatch("projectExample", &json!({})).unwrap();
        let mut req = json!({"file":file,"project":project});
        let save = |r: &Value| operate(root, "projectSave", r);
        let first = save(&req).unwrap();
        assert!(save(&req).is_err());
        req["revision"] = first["revision"].clone();
        let mut partial = NamedTempFile::new_in(root).unwrap();
        partial.write_all(b"{").unwrap();
        assert_eq!(
            operate(root, "projectFiles", &json!({})).unwrap()["files"],
            json!([file])
        );
        assert_eq!(
            operate(root, "projectOpen", &req).unwrap()["project"],
            project
        );
        let mut invalid = req.clone();
        invalid["project"]["version"] = json!(2);
        assert!(save(&invalid).is_err());
        std::thread::scope(|scope| {
            let handles = ["Left", "Right"].map(|name| {
                let mut edit = req.clone();
                edit["project"]["name"] = json!(name);
                scope.spawn(move || save(&edit))
            });
            assert_eq!(
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap())
                    .filter(Result::is_ok)
                    .count(),
                1
            );
        });
        assert!(save(&req).is_err());
        fs::write(&path, "invalid").unwrap();
        assert!(operate(root, "projectOpen", &req).is_err());
        assert!(save(&req).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "invalid");
        fs::remove_file(&path).unwrap();
        assert!(save(&req).is_err());
        assert!(!path.exists());
        req["file"] = json!("../escape.noesis.json");
        assert!(save(&req).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(partial.path(), &path).unwrap();
            assert!(read(&path).is_err());
        }
    }
}
