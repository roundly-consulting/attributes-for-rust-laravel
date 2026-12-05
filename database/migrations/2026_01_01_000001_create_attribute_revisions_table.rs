//! The audit trail: one row per attach, update, meta change and detach, with the old and new
//! raw values (ciphertext for encrypted attributes), their types and meta.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("attribute_revisions", |table| {
            table.id();
            table.nullable_morphs("owner");
            table.string("name");
            table.string("type");
            table.text("old_value").nullable();
            table.text("new_value").nullable();
            table.string("old_value_type").nullable();
            table.string("new_value_type").nullable();
            table.jsonb("old_meta").nullable();
            table.jsonb("new_meta").nullable();
            table.timestamps();
            table.soft_deletes();
            table.index(["owner_type", "owner_id", "name"]);
        })
        .await
}
