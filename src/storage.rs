//! Transactions and the write path's shared pieces.

use laravel::db;

use crate::error::AttributesError;

/// Runs `work` in a database transaction (a savepoint inside another), returning its own error
/// as it was.
pub(crate) async fn transaction<T, F>(work: F) -> Result<T, AttributesError>
where
    F: AsyncFnOnce() -> Result<T, AttributesError>,
{
    let mut failure: Option<AttributesError> = None;
    let result = Box::pin(db::transaction(async |_tx| match work().await {
        Ok(value) => Ok(value),
        Err(error) => {
            let rollback = laravel::Error::msg("attributes rolled back its transaction");
            failure = Some(error);
            Err(rollback)
        }
    }))
    .await;
    match result {
        Ok(value) => Ok(value),
        Err(error) => Err(failure.take().unwrap_or_else(|| AttributesError::lift(error))),
    }
}

/// [`transaction`], with the owner's row locked first, so whole-set writes on one owner run one
/// at a time (the PHP `OwnerTransaction::runLocked`). An owner whose row is gone is refused as
/// unsaved, naming `name` (the first attribute written).
pub(crate) async fn locked<T, F>(owner: &crate::Owner, name: Option<&str>, work: F) -> Result<T, AttributesError>
where
    F: AsyncFnOnce() -> Result<T, AttributesError>,
{
    transaction(async || {
        let found = owner.lock().await.map_err(AttributesError::from)?;
        if let Some(name) = name
            && !found
        {
            return Err(AttributesError::UnsavedOwner {
                name: name.to_owned(),
                owner: owner.morph().to_owned(),
            });
        }
        work().await
    })
    .await
}
