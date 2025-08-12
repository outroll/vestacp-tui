use thiserror::Error;

use crate::incus::IncusError;
use crate::models::{ContainerTemplateError, PersistencyError};

#[derive(Debug, Error)]
#[allow(clippy::large_enum_variant)]
pub enum ContainerOperationError {
    #[error(transparent)]
    Incus(#[from] IncusError),
    #[error(transparent)]
    Reqwest(#[from] reqwest::Error),
    #[error(transparent)]
    PersistencyError(#[from] PersistencyError),
    #[error(transparent)]
    ContainerTemplate(#[from] ContainerTemplateError),
}
