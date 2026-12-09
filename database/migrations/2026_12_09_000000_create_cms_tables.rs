use laravel::db::AnyTransaction;

// The PHP package's eleven migrations (cms_ prefix) plus cms_media, which replaces
// spatie/laravel-medialibrary's `media` table.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("cms_pages", |table| {
            table.id();
            table
                .foreign_id("parent_id")
                .nullable()
                .references("cms_pages")
                .null_on_delete();
            table.json("title");
            table.json("slug");
            table.json("body");
            table.string("status").default("draft");
            table.integer("order").unsigned().default(0);
            table.timestamp("published_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("cms_posts", |table| {
            table.id();
            table.big_integer("author_id").unsigned().nullable();
            table.json("title");
            table.json("slug");
            table.json("excerpt").nullable();
            table.json("body");
            table.string("status").default("draft");
            table.timestamp("published_at").nullable();
            table.timestamps();
            table.index(["author_id"]);
        })
        .await?;

    tx.schema()
        .create("cms_categories", |table| {
            table.id();
            table
                .foreign_id("parent_id")
                .nullable()
                .references("cms_categories")
                .null_on_delete();
            table.json("name");
            table.json("slug");
            table.integer("order").unsigned().default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("cms_tags", |table| {
            table.id();
            table.json("name");
            table.json("slug");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("cms_categorizables", |table| {
            table
                .foreign_id("category_id")
                .references("cms_categories")
                .cascade_on_delete();
            table.morphs("categorizable");
            table.timestamps();
            table
                .primary(["category_id", "categorizable_id", "categorizable_type"])
                .name("categorizables_primary");
        })
        .await?;

    tx.schema()
        .create("cms_taggables", |table| {
            table
                .foreign_id("tag_id")
                .references("cms_tags")
                .cascade_on_delete();
            table.morphs("taggable");
            table.timestamps();
            table
                .primary(["tag_id", "taggable_id", "taggable_type"])
                .name("taggables_primary");
        })
        .await?;

    tx.schema()
        .create("cms_comments", |table| {
            table.id();
            table.morphs("commentable");
            table
                .foreign_id("parent_id")
                .nullable()
                .references("cms_comments")
                .cascade_on_delete();
            table.big_integer("user_id").unsigned().nullable();
            table.string("author_name").nullable();
            table.string("author_email").nullable();
            table.text("body");
            table.string("status").default("pending");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("cms_revisions", |table| {
            table.id();
            table.morphs("revisionable");
            table.big_integer("user_id").unsigned().nullable();
            table.json("data");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("cms_seo_metas", |table| {
            table.id();
            table.morphs("seoable");
            table.json("meta_title").nullable();
            table.json("meta_description").nullable();
            table.string("meta_image").nullable();
            table.string("canonical_url").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("cms_menus", |table| {
            table.id();
            table.string("name");
            table.string("slug").unique();
            table.string("location").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("cms_menu_items", |table| {
            table.id();
            table
                .foreign_id("menu_id")
                .references("cms_menus")
                .cascade_on_delete();
            table
                .foreign_id("parent_id")
                .nullable()
                .references("cms_menu_items")
                .cascade_on_delete();
            table.json("label");
            table.string("url").nullable();
            table.nullable_morphs("linkable");
            table.string("target").default("_self");
            table.integer("order").unsigned().default(0);
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("cms_media", |table| {
            table.id();
            table.morphs("model");
            table.string("collection_name");
            table.string("disk");
            table.string("path").nullable();
            table.string("file_name");
            table.string("mime_type");
            table.big_integer("size").unsigned();
            table.integer("order_column").unsigned().default(0);
            table.timestamps();
            table.index(["model_type", "model_id", "collection_name"]);
        })
        .await?;

    Ok(())
}
