//! Who a revision records as its actor (the PHP twin's `RevisionActor`): the actor a write names
//! with [`OwnerAttributes::by`](crate::OwnerAttributes::by), else the application's resolver.
//!
//! A named actor lives in a task-local scope around the write, so it never leaks into another
//! request or a dispatched job.

use std::fmt;
use std::sync::{Arc, RwLock};

use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::error::AttributesError;

tokio::task_local! {
    static NAMED: Option<ModelRef>;
}

/// Resolves the actor of a write that names none (the PHP `resolveActorUsing` closure).
pub type ActorResolver = Arc<dyn Fn() -> Option<ModelRef> + Send + Sync>;

/// The application's actor resolver, a container singleton.
#[derive(Default)]
pub(crate) struct RevisionActor {
    resolver: RwLock<Option<ActorResolver>>,
}

impl fmt::Debug for RevisionActor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let set = self.resolver.read().is_ok_and(|resolver| resolver.is_some());
        formatter.debug_struct("RevisionActor").field("resolver", &set).finish()
    }
}

impl RevisionActor {
    /// Sets (or, with `None`, clears) the resolver.
    pub(crate) fn resolve_using(&self, resolver: Option<ActorResolver>) {
        if let Ok(mut slot) = self.resolver.write() {
            *slot = resolver;
        }
    }

    /// The actor: the named one, else the resolver's.
    ///
    /// # Errors
    ///
    /// [`AttributesError::InvalidActor`] when the resolver gives an actor without an integer key.
    pub(crate) fn current(&self) -> Result<Option<ModelRef>, AttributesError> {
        if let Ok(named) = NAMED.try_with(Clone::clone) {
            return Ok(named);
        }
        let resolver = self.resolver.read().ok().and_then(|slot| slot.clone());
        resolver.map_or(Ok(None), |resolve| resolve().map(checked).transpose())
    }
}

/// Runs `work` with `actor` named as the actor of its revisions.
pub(crate) async fn named<T>(actor: Option<ModelRef>, work: impl Future<Output = T>) -> T {
    NAMED.scope(actor, work).await
}

/// The actor, refused unless its key is a positive integer (the revision's `actor_id` column is
/// a `bigint`).
pub(crate) fn checked(actor: ModelRef) -> Result<ModelRef, AttributesError> {
    if actor.int_key().is_some_and(|id| id > 0) {
        Ok(actor)
    } else {
        Err(AttributesError::InvalidActor {
            actor: actor.kind.clone(),
        })
    }
}

/// The actor's integer key.
pub(crate) fn key(actor: &ModelRef) -> Option<i64> {
    actor.int_key()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_named_actor_stays_in_its_scope() {
        let actors = RevisionActor::default();
        actors.resolve_using(Some(Arc::new(|| Some(ModelRef::new("user", 9)))));
        let inside = named(Some(ModelRef::new("user", 1)), async { actors.current() }).await;
        assert_eq!(inside.ok().flatten(), Some(ModelRef::new("user", 1)));
        let nobody = named(None, async { actors.current() }).await;
        assert_eq!(nobody.ok().flatten(), None);
        assert_eq!(actors.current().ok().flatten(), Some(ModelRef::new("user", 9)));
        let spawned = named(Some(ModelRef::new("user", 1)), async {
            tokio::spawn(async { NAMED.try_with(Clone::clone).is_ok() })
                .await
                .unwrap_or(true)
        })
        .await;
        assert!(!spawned, "a spawned task must not inherit the named actor");
        actors.resolve_using(Some(Arc::new(|| Some(ModelRef::new("user", "abc")))));
        assert!(matches!(actors.current(), Err(AttributesError::InvalidActor { .. })));
        actors.resolve_using(None);
        assert_eq!(actors.current().ok().flatten(), None);
        assert!(format!("{actors:?}").contains("false"));
        assert_eq!(key(&ModelRef::new("user", "7")), Some(7));
        assert!(checked(ModelRef::new("user", "7")).is_ok());
    }

    #[test]
    fn only_a_canonical_key_names_an_actor() {
        for spelling in ["05", "+5", " 5", "5 ", "-5"] {
            assert_eq!(key(&ModelRef::new("user", spelling)), None, "{spelling:?}");
            assert!(checked(ModelRef::new("user", spelling)).is_err(), "{spelling:?}");
        }
    }
}
