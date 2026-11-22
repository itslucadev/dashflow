pub const PLAN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.plan"));
pub const COMPAT: &str = include_str!(concat!(env!("OUT_DIR"), "/compat.json"));
include!(concat!(env!("OUT_DIR"), "/entry.rs"));
