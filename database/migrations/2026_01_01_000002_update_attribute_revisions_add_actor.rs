//! Who made each revision: the actor's morph name and key.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("attribute_revisions", |table| {
            table.nullable_morphs("actor");
        })
        .await
}
