//! One row per owner + attribute name (trashed rows included): the stored value, its type,
//! whether it is encrypted, the unique-index hash and the meta. Soft-deleted through `deleted_at`.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("attributes", |table| {
            table.id();
            // `ATTRIBUTES_KEY_TYPE`: the crate's `uuid-keys` / `ulid-keys` feature picks the columns.
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            table.nullable_morphs("owner");
            #[cfg(feature = "uuid-keys")]
            table.nullable_uuid_morphs("owner");
            #[cfg(feature = "ulid-keys")]
            table.nullable_ulid_morphs("owner");
            table.string("name");
            table.text("value").nullable();
            table.string("value_type").nullable().default("string");
            table.boolean("is_encrypted").default("0");
            // A deterministic hash of a value under a `unique` definition (keyed for encrypted
            // values); the unique index makes uniqueness a database guarantee.
            table.string("unique_hash").length(64).nullable().unique();
            table.jsonb("meta").nullable();
            table.timestamps();
            table.soft_deletes();
            // Re-attaching a detached name restores its row.
            table.unique(["owner_type", "owner_id", "name"]);
        })
        .await
}
