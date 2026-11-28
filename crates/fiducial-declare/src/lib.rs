pub mod agents;
pub mod gate;
pub mod keys;
pub mod leak;
pub mod manifest;
pub mod patterns;
pub mod repo;
pub mod session;

pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DECLARED_DIR: &str = "declared";
pub const PUBLIC_KEY_PATH: &str = "declarations/signing-key.pub.json";
