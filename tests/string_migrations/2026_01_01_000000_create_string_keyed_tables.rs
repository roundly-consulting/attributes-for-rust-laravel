//! Host tables keyed by the build's owner and actor key types.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("gadgets", |table| {
            #[cfg(feature = "uuid-keys")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-keys")]
            table.ulid("id").primary();
            #[cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]
            table.id();
            table.string("name").default("gadget");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("agents", |table| {
            #[cfg(feature = "uuid-actor-keys")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-actor-keys")]
            table.ulid("id").primary();
            #[cfg(not(any(feature = "uuid-actor-keys", feature = "ulid-actor-keys")))]
            table.id();
            table.string("name").default("agent");
            table.timestamps();
        })
        .await
}
