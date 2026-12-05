//! The service provider: config, the API with its definitions, the migrations and the commands.

use std::fmt;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use package_toolkit_for_rust_laravel::reference;

use crate::actor::RevisionActor;
use crate::config::AttributesConfig;
use crate::contract::AttributesApi;
use crate::definition::AttributeDefinition;
use crate::error::AttributesError;
use crate::manager::AttributesManager;
use crate::registry::AttributeRegistry;

laravel::db::migrations!(fn migrations = "database/migrations");

/// Registers the package: config, the [`AttributesApi`] holding the global definitions, the three
/// migrations and the `attributes:list` / `attributes:prune` commands.
///
/// ```ignore
/// providers.add(
///     AttributesServiceProvider::new()
///         .define(AttributeDefinition::new("rating", AttributeType::Integer).rules([Rule::min_value(1), Rule::max_value(5)]))
///         .define(AttributeDefinition::new("sku", AttributeType::String).unique(UniqueScope::Global)),
/// );
/// ```
#[derive(Clone, Default)]
pub struct AttributesServiceProvider {
    definitions: Vec<AttributeDefinition>,
}

impl fmt::Debug for AttributesServiceProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AttributesServiceProvider")
            .field("definitions", &self.definitions.len())
            .finish()
    }
}

impl AttributesServiceProvider {
    /// The provider, with no global definitions yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a global definition (the PHP `attributes.definitions` config entry).
    #[must_use]
    pub fn define(mut self, definition: AttributeDefinition) -> Self {
        self.definitions.push(definition);
        self
    }
}

impl ServiceProvider for AttributesServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
        reference::register_default(app);
        let registry = Arc::new(AttributeRegistry::with(self.definitions.iter().cloned()));
        let manager = Arc::new(AttributesManager::new(registry, Arc::new(RevisionActor::default())));
        // The concrete manager too, so hosts can build the actions (`from_container`).
        app.instance_as(Arc::clone(&manager));
        app.instance_as(manager as Arc<dyn AttributesApi>);
        if app.config().section::<AttributesConfig>().run_migrations {
            app.migrations().add(migrations());
        }
    }

    // The trait's method is async; checking the settings needs no await.
    #[allow(clippy::unused_async_trait_impl)]
    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        app.config()
            .section::<AttributesConfig>()
            .validate()
            .map_err(AttributesError::InvalidConfiguration)?;
        Ok(())
    }
}
