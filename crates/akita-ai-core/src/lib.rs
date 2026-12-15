//! Core AI quota, 30-day usage, and local AI parameter/telemetry logic for `akita-shell`.

#![forbid(unsafe_code)]

pub mod local_ai;
pub mod quotas;
pub mod usage_30d;
