//! Shared core: data model, variable resolver, request rendering, YAML serialization.
//! Used by the backend API and (later) the CLI runner.

pub mod apply;
pub mod csv;
pub mod model;
pub mod multipart;
pub mod resolver;
pub mod script;
pub mod secret;
pub mod share;
pub mod yaml;

pub use apply::{
    base64_decode, base64_encode, mask_url, render, render_masked, render_with_defaults, Rendered,
};
pub use model::*;
pub use resolver::{resolve, Ctx, Resolved};
pub use script::{Host, Outcome, TestResult};
pub use secret::{SecretError, SecretKey};
