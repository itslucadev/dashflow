use contract::DataSource;
use exact_runner::{DataError, Value};

/// What the build asks instead of the app's own data. Exact boots the app once while building and
/// compiles every answer into the binary, so an answer from `Dashflow` would ship this Mac's
/// clipboard history. Nothing is answered here: every resource keeps its placeholder until launch.
struct Unanswered;

impl DataSource for Unanswered {
    fn query(&mut self, source: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::DeferredAtBake {
            message: format!("{source} needs the running desktop"),
            warning: false,
        })
    }
}

fn main() {
    let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    contract::rerun_if_changed(&app.join("app.contract"));
    println!("cargo:rerun-if-changed=../app.json");
    println!("cargo:rerun-if-changed=../data");
    let plan = contract::compile_path(&app.join("app.contract")).expect("compile Contract");
    let baked = contract::bake(plan, Unanswered).expect("bake Contract");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("app.plan"), baked.encode()).unwrap();
    let manifest = contract::Manifest::read(&app).expect("read app manifest");
    let target = std::env::var("TARGET").unwrap();
    let compat = exact_bake::compatibility_id(
        &app,
        "macos",
        &target,
        &manifest,
        Some(dashflow_data::Dashflow::default().grants()),
        exact_bake::hands_out_work!(dashflow_data::Dashflow::default()),
    )
    .expect("compute compatibility");
    std::fs::write(out.join("compat.json"), compat.to_json()).unwrap();
    let entry = contract::rust_entry(
        "exact_data_host::Storage<dashflow_data::Dashflow>",
        "exact_data_host::Storage::new(dashflow_data::Dashflow::default())",
        compat.inputs["rustMode"].as_str().unwrap(),
        &compat.inputs,
    )
    .expect("generate Rust entry");
    std::fs::write(
        out.join("entry.rs"),
        format!(
            "{entry}\n{}\nexact_apple::host!(AppData, PLAN, COMPAT; linked = EXACT_LINKED);\n",
            exact_bake::apple_link(&compat, "exact_apple"),
        ),
    )
    .unwrap();
}
