//! Asking an AI, with the reader's own key.

use crate::{Problem, said};
use diptych_core::service;

#[derive(uniffi::Enum, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Service {
    Gemini,
    Claude,
}

impl From<Service> for service::Service {
    fn from(s: Service) -> Self {
        match s {
            Service::Gemini => service::Service::Gemini,
            Service::Claude => service::Service::Claude,
        }
    }
}

#[derive(uniffi::Record, Debug, Clone, PartialEq)]
pub struct Model {
    pub id: String,
    pub name: String,
}

/// The models that a key may use, the usual one first. `address` is for tests.
#[uniffi::export]
pub fn models(of: Service, key: &str, address: Option<String>) -> Result<Vec<Model>, Problem> {
    let of: service::Service = of.into();
    let mut all = service::models(of, address.as_deref().unwrap_or(of.address()), key).map_err(said)?;
    if let Some(at) = of.usual(&all).and_then(|usual| all.iter().position(|m| m == usual)) {
        all[..=at].rotate_right(1);
    }
    Ok(all.into_iter().map(|m| Model { id: m.id, name: m.name }).collect())
}

/// Ask, and wait for the whole answer.
#[uniffi::export]
pub fn ask(of: Service, key: &str, model: &str, system: &str, input: &str, address: Option<String>) -> Result<String, Problem> {
    let of: service::Service = of.into();
    service::ask(of, address.as_deref().unwrap_or(of.address()), key, model, system, input).map_err(said)
}
