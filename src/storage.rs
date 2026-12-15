//! Transactions and the write path's shared pieces.

use laravel::db;

use crate::error::AttributesError;

/// Runs `work` in a database transaction (a savepoint inside another), returning its own error
/// as it was.
pub(crate) async fn transaction<T, F>(work: F) -> Result<T, AttributesError>
where
    F: AsyncFnOnce() -> Result<T, AttributesError>,
{
    let connection = db::default_connection().map_err(AttributesError::lift)?;
    transaction_on(&connection, work).await
}

/// [`transaction`] on `connection`.
async fn transaction_on<T, F>(connection: &db::AnyConnection, work: F) -> Result<T, AttributesError>
where
    F: AsyncFnOnce() -> Result<T, AttributesError>,
{
    let mut failure: Option<AttributesError> = None;
    let result = Box::pin(connection.transaction(async |_tx| match work().await {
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
    let locked = async || {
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
    };
    // An owner on another connection: its row lock only holds inside a transaction on that
    // connection, kept open until the attribute write commits (PHP's `runLocked`).
    match owner
        .connection()
        .filter(|connection| *connection != db::manager().default_connection_name())
    {
        Some(connection) => {
            let connection = db::connection(connection).map_err(AttributesError::lift)?;
            transaction_on(&connection, locked).await
        }
        None => locked().await,
    }
}
