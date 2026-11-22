use exact_runner::Value;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

pub struct App {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub icon: std::cell::OnceCell<String>,
}

pub fn discover() -> Vec<App> {
    let mut roots = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        roots.push(PathBuf::from(home).join("Applications"));
    }
    let mut apps = Vec::new();
    let mut paths = HashSet::new();
    for root in roots {
        scan(&root, 0, &mut apps, &mut paths);
    }
    // Finder is user-facing but lives outside /System/Applications. Do not
    // index the internal agents and helpers beside it in CoreServices.
    add_app(
        Path::new("/System/Library/CoreServices/Finder.app"),
        &mut apps,
        &mut paths,
    );
    apps.sort_by_cached_key(|a| a.name.to_lowercase());
    apps
}

fn scan(dir: &Path, depth: usize, apps: &mut Vec<App>, paths: &mut HashSet<PathBuf>) {
    let Ok(items) = std::fs::read_dir(dir) else {
        return;
    };
    for item in items.flatten() {
        let path = item.path();
        if path.extension().is_some_and(|s| s == "app") {
            add_app(&path, apps, paths);
        } else if depth < 2
            && item
                .file_type()
                .is_ok_and(|t| t.is_dir() && !t.is_symlink())
        {
            scan(&path, depth + 1, apps, paths);
        }
    }
}

fn add_app(path: &Path, apps: &mut Vec<App>, paths: &mut HashSet<PathBuf>) {
    let Ok(canonical) = path.canonicalize() else {
        return;
    };
    if !paths.insert(canonical) {
        return;
    }
    let Ok(info) = plist::Value::from_file(path.join("Contents/Info.plist")) else {
        return;
    };
    let Some(info) = info.as_dictionary() else {
        return;
    };
    if info
        .get("LSBackgroundOnly")
        .and_then(plist::Value::as_boolean)
        == Some(true)
    {
        return;
    }
    let name = info
        .get("CFBundleDisplayName")
        .or_else(|| info.get("CFBundleName"))
        .and_then(plist::Value::as_string)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        });
    // A path key distinguishes multiple installed copies of the same bundle.
    apps.push(App {
        id: format!("app:{}", path.display()),
        name,
        path: path.to_path_buf(),
        icon: std::cell::OnceCell::new(),
    });
}

pub fn search(apps: &[App], query: &str) -> Vec<Value> {
    let query = query.trim().to_lowercase();
    let mut matches: Vec<_> = apps
        .iter()
        .filter_map(|app| {
            let name = app.name.to_lowercase();
            let score = if query.is_empty() || name == query {
                0
            } else if name.starts_with(&query) {
                1
            } else if name.contains(&query) {
                2
            } else {
                return None;
            };
            Some((score, app))
        })
        .collect();
    matches.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.name.to_lowercase().cmp(&b.1.name.to_lowercase()))
    });
    matches
        .into_iter()
        .take(100)
        .map(|(_, app)| {
            Value::record(vec![
                Value::str(&app.id),
                Value::str(&app.name),
                Value::str(&app.path.to_string_lossy()),
                Value::str(app.icon.get_or_init(|| {
                    #[cfg(target_os = "macos")]
                    {
                        super::images::app_icon(&app.path)
                    }
                    #[cfg(not(target_os = "macos"))]
                    {
                        "symbol:sf/app".into()
                    }
                })),
                Value::str(""),
                Value::str(""),
                Value::str(""),
                Value::str(""),
            ])
        })
        .collect()
}
