use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name").default("user");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("teams", |table| {
            table.id();
            table.string("name").default("team");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("products", |table| {
            table.id();
            table.string("name").default("product");
            table.big_integer("team_id").nullable();
            table.string("tenant").nullable();
            table.timestamps();
            table.timestamp("deleted_at").nullable();
        })
        .await?;
    tx.schema()
        .create("gadgets", |table| {
            table.id();
            table.uuid("team_id").nullable();
            table.ulid("batch").nullable();
            table.timestamps();
        })
        .await
}
