use std::path::PathBuf;

pub fn directory() -> PathBuf {
    // An explicit directory, for an isolated end-to-end run of the real app; every store follows it.
    if let Some(dir) = std::env::var_os("DASHFLOW_DATA_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    if std::env::var_os("EXACT_AGENT").is_some() {
        let name =
            std::env::var("EXACT_AGENT_STORAGE").unwrap_or_else(|_| std::process::id().to_string());
        let name: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '.' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        return std::env::temp_dir().join("dashflow-tools-tests").join(name);
    }
    support_directory()
}
/// The user-level data directory every store defaults to. A development build (Exact's
/// `host-dev` profile, the one with debug assertions; a production bake uses the release
/// profile) gets its own directory, so a build under test never migrates the installed app's data.
pub fn support_directory() -> PathBuf {
    let name = if cfg!(debug_assertions) {
        "Dashflow Dev"
    } else {
        "Dashflow"
    };
    home().join("Library/Application Support").join(name)
}
pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}
pub fn expand(value: &str) -> PathBuf {
    if value == "~" {
        home()
    } else if let Some(rest) = value.strip_prefix("~/") {
        home().join(rest)
    } else {
        PathBuf::from(value)
    }
}
pub fn entry(
    id: &str,
    title: &str,
    subtitle: &str,
    symbol: &str,
    preview: &str,
) -> exact_runner::Value {
    use exact_runner::Value;
    Value::record(vec![
        Value::str(id),
        Value::str(title),
        Value::str(subtitle),
        Value::str(symbol),
        Value::str(preview),
        Value::str(""),
        Value::str(""),
        Value::str(""),
    ])
}
pub fn matches(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    query
        .split_whitespace()
        .all(|part| text.contains(&part.to_lowercase()))
}
