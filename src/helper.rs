//! The facade stand-in: the API as registered in the container.

use laravel::container::Inject;

use crate::contract::AttributesApi;
use crate::error::AttributesError;

/// The package's API, as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// When the provider isn't registered.
pub async fn attributes() -> laravel::Result<Inject<dyn AttributesApi>> {
    laravel::resolve::<dyn AttributesApi>().await
}

/// [`attributes()`], with the package's error.
pub(crate) async fn api() -> Result<Inject<dyn AttributesApi>, AttributesError> {
    Ok(attributes().await?)
}
