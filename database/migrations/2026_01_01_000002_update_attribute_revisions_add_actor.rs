//! Who made each revision: the actor's morph name and key.

use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("attribute_revisions", |table| {
            // `ATTRIBUTES_ACTOR_KEY_TYPE`: the `uuid-actor-keys` / `ulid-actor-keys` feature picks
            // the columns.
            #[cfg(not(any(feature = "ulid-actor-keys", feature = "uuid-actor-keys")))]
            table.nullable_morphs("actor");
            #[cfg(feature = "uuid-actor-keys")]
            table.nullable_uuid_morphs("actor");
            #[cfg(feature = "ulid-actor-keys")]
            table.nullable_ulid_morphs("actor");
        })
        .await
}
