//! Notes are ordinary local Markdown files, atomically saved and recoverably trashed.
use super::local;
use exact_runner::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub fn folder(value: &str) -> PathBuf {
    if value.trim().is_empty() {
        local::directory().join("Notes")
    } else {
        local::expand(value)
    }
}
fn path(root: &Path, id: &str) -> Result<PathBuf, String> {
    if id.is_empty() || id.starts_with('.') || id.contains(['/', '\\']) || !id.ends_with(".md") {
        return Err("Invalid note identifier.".into());
    }
    let p = root.join(id);
    if fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("Symbolic links are not editable notes.".into());
    }
    Ok(p)
}
pub fn list(location: &str, query: &str) -> Value {
    let root = folder(location);
    let mut results = vec![];
    let items = match fs::read_dir(&root) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return super::catalog_value(vec![], "Create your first Markdown note.");
        }
        Err(e) => return super::catalog_value(vec![], &e.to_string()),
    };
    for item in items.flatten() {
        let p = item.path();
        if !item.file_type().is_ok_and(|t| t.is_file()) || p.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let Ok(body) = fs::read_to_string(&p) else {
            continue;
        };
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        let title = title(&body);
        if local::matches(&format!("{title} {body}"), query) {
            let modified = item
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(UNIX_EPOCH);
            results.push((
                modified,
                local::entry(
                    &format!("note:{name}"),
                    &title,
                    &body
                        .lines()
                        .skip(1)
                        .find(|l| !l.trim().is_empty())
                        .unwrap_or("")
                        .chars()
                        .take(100)
                        .collect::<String>(),
                    "symbol:sf/note.text",
                    "",
                ),
            ));
        }
    }
    results.sort_by_key(|x| std::cmp::Reverse(x.0));
    super::catalog_value(
        results.into_iter().map(|(_, v)| v).collect(),
        &root.to_string_lossy(),
    )
}
fn title(body: &str) -> String {
    body.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("Untitled")
        .trim_start_matches('#')
        .trim()
        .chars()
        .take(100)
        .collect()
}
pub fn load(location: &str, id: &str) -> Value {
    let result = (|| {
        let p = path(&folder(location), id)?;
        let body = fs::read_to_string(p).map_err(|e| e.to_string())?;
        Ok::<_, String>((id.to_owned(), body))
    })();
    document(result)
}
fn document(result: Result<(String, String), String>) -> Value {
    let (id, body, error) = match result {
        Ok((id, body)) => (id, body, String::new()),
        Err(e) => (String::new(), String::new(), e),
    };
    Value::record(vec![
        Value::str(&id),
        Value::str(&body),
        Value::str(&title(&body)),
        Value::str(&error),
    ])
}
pub fn create(location: &str) -> Value {
    document((|| {
        let root = folder(location);
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let id = format!("note-{stamp}.md");
        let p = path(&root, &id)?;
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)
            .map_err(|e| e.to_string())?;
        Ok((id, String::new()))
    })())
}
pub fn save(location: &str, id: &str, body: &str) -> Result<(), String> {
    if body.len() > 5_000_000 {
        return Err("Notes are limited to 5 MB.".into());
    }
    let root = folder(location);
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let target = path(&root, id)?;
    if !target.is_file() {
        return Err("This note was removed. Create a new note to keep your text.".into());
    }
    let temporary = root.join(format!(".{id}.{}.tmp", std::process::id()));
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary).map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(body.as_bytes())?;
        fs::rename(&temporary, &target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.map_err(|e: std::io::Error| e.to_string())
}
pub fn delete(location: &str, id: &str) -> Result<(), String> {
    let p = path(&folder(location), id)?;
    super::system::trash(&p)
}
