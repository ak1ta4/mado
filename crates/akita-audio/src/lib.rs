//! Audio device and session control for `akita-shell`.

pub mod error;
pub mod mixer;
pub mod policy_config;

pub use error::AudioError;
pub use mixer::{AudioManager, percent_to_scalar, scalar_to_percent, select_next_device};
pub use policy_config::set_default_endpoint_all_roles;
