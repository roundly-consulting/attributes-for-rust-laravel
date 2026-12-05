//! The facade stand-in: the API as registered in the container.

use laravel::container::Inject;

use crate::contract::AttributesApi;
use crate::error::AttributesError;

/// The package's API, as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// [`NoApplication`](package_toolkit_for_rust_laravel::app::NoApplication) outside a running
/// application (never a panic), or the container's error when the provider isn't registered.
pub async fn attributes() -> laravel::Result<Inject<dyn AttributesApi>> {
    package_toolkit_for_rust_laravel::app::resolve::<dyn AttributesApi>().await
}

/// [`attributes()`], with the package's error.
pub(crate) async fn api() -> Result<Inject<dyn AttributesApi>, AttributesError> {
    Ok(attributes().await?)
}
