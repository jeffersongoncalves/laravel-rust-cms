use laravel::config::Env;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel_rust_cms::{
    Category, CmsConfig, CmsServiceProvider, CommentStatus, Menu, MenuItem, Morphable, NewComment,
    Page, PageStatus, Post, PostStatus, SeoData, Tag, Translations, settings, sitemap_xml,
};

fn app(db: &str, extra: &[(&str, &str)]) -> Application {
    let url = format!("sqlite://target/cms-{db}.sqlite?mode=rwc");
    let mut env = vec![
        ("APP_ENV", "testing"),
        (
            "APP_KEY",
            "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        ),
        ("APP_URL", "https://example.com"),
        ("SESSION_DRIVER", "memory"),
        ("DB_CONNECTION", "primary"),
        ("DATABASE_URL", url.as_str()),
    ];
    env.extend_from_slice(extra);
    Application::configure()
        .replace_env(Env::from_iter(env))
        .with_providers(|providers| {
            providers.add(CmsServiceProvider);
        })
        .refresh_database()
        .create()
}

fn t(en: &str) -> Translations {
    Translations::from([("en", en)])
}

async fn page(title: &str, status: PageStatus, parent_id: Option<i64>) -> Page {
    let (title, slug, body) = (t(title), t(&title.to_lowercase()), t("<p>body</p>"));
    create!(Page {
        title,
        slug,
        body,
        status,
        parent_id,
    })
    .await
    .unwrap()
}

async fn post(title: &str, status: PostStatus) -> Post {
    let (title, slug, body) = (t(title), t(&title.to_lowercase()), t("<p>body</p>"));
    create!(Post {
        title,
        slug,
        body,
        status,
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn config_reads_the_app_locales() {
    let app = app(
        "config",
        &[
            ("APP_AVAILABLE_LOCALES", "en, pt_BR"),
            ("APP_FALLBACK_LOCALE", "pt_BR"),
            ("CMS_SITEMAP_POST_URL", "false"),
        ],
    );
    app.scope(async || {
        let config = settings();
        assert_eq!(config.locales, ["en", "pt_BR"]);
        assert_eq!(config.fallback_locale, "pt_BR");
        assert_eq!(config.sitemap_post_url, None);
        assert_eq!(
            config.media_collections,
            CmsConfig::default().media_collections
        );
        assert_eq!(
            Translations::from([("pt_BR", "Olá"), ("en", "")]).translate("en"),
            Some("Olá")
        );
    })
    .await;
}

#[tokio::test]
async fn pages_store_translations_nest_and_scope_published() {
    let app = app("pages", &[]);
    app.scope(async || {
        let title = Translations::from([("en", "Home"), ("pt", "Início")]);
        let home = create!(Page {
            title,
            slug: (Translations::from([("en", "home"), ("pt", "inicio")])),
            body: (t("")),
        })
        .await?;
        let fresh = Page::find(home.id).await?.unwrap();
        assert_eq!(fresh.title.translate("pt"), Some("Início"));
        assert_eq!(fresh.title.translate("fr"), Some("Home"));
        assert_eq!(fresh.status, PageStatus::Draft);

        let child = page("About", PageStatus::Draft, Some(home.id)).await;
        assert_eq!(home.children().count().await?, 1);
        assert_eq!(child.parent().await?.unwrap().id, home.id);

        page("Live", PageStatus::Published, None).await;
        let mut later = page("Later", PageStatus::Published, None).await;
        update!(later {
            published_at: Some(Timestamp::now() + 2.hours()),
        })
        .await?;
        assert_eq!(Page::query().filter(Page::published()).count().await?, 1);
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn posts_scope_published_and_attach_categories_and_tags() {
    let app = app("posts", &[]);
    app.scope(async || {
        post("Draft", PostStatus::Draft).await;
        post("Scheduled", PostStatus::Scheduled).await;
        let p = post("Live", PostStatus::Published).await;
        assert_eq!(Post::query().filter(Post::published()).count().await?, 1);

        let category = create!(Category {
            name: (t("News")),
            slug: (t("news")),
        })
        .await?;
        let tag = create!(Tag {
            name: (Translations::from([("en", "Laravel"), ("pt", "Laravel")])),
            slug: (t("laravel")),
        })
        .await?;
        let owner = p.morph();
        owner.attach_category(category.id).await?;
        owner.attach_tag(tag.id).await?;
        assert!(owner.attach_tag(tag.id).await.is_err());
        assert_eq!(owner.categories().await?.len(), 1);
        assert_eq!(owner.tags().await?[0].name.get("en"), Some("Laravel"));
        owner.detach_tag(tag.id).await?;
        assert!(owner.tags().await?.is_empty());
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn categories_build_a_tree() {
    let app = app("categories", &[]);
    app.scope(async || {
        let parent = create!(Category {
            name: (t("Parent")),
            slug: (t("parent")),
        })
        .await?;
        let child = create!(Category {
            parent_id: parent.id,
            name: (t("Child")),
            slug: (t("child")),
        })
        .await?;
        assert_eq!(parent.children().count().await?, 1);
        assert_eq!(child.parent().await?.unwrap().id, parent.id);
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn comments_thread_and_scope_approved() {
    let app = app("comments", &[]);
    app.scope(async || {
        let p = post("Hello", PostStatus::Published).await;
        let owner = p.morph();
        let comment = owner
            .add_comment(NewComment {
                author_name: Some("Jane".into()),
                author_email: Some("jane@example.com".into()),
                status: CommentStatus::Approved,
                ..NewComment::new("Great post!")
            })
            .await?;
        owner
            .add_comment(NewComment {
                status: CommentStatus::Spam,
                ..NewComment::new("buy now")
            })
            .await?;
        let reply = owner
            .add_comment(NewComment {
                parent_id: Some(comment.id),
                status: CommentStatus::Approved,
                ..NewComment::new("I agree")
            })
            .await?;
        assert_eq!(owner.comments().count().await?, 3);
        assert_eq!(owner.approved_comments().count().await?, 2);
        assert_eq!(comment.replies().count().await?, 1);
        assert_eq!(reply.parent().await?.unwrap().id, comment.id);
        assert_eq!(comment.commentable(), owner);
        assert_eq!(
            comment.commentable().kind,
            "JeffersonGoncalves\\Cms\\Models\\Post"
        );
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn revisions_snapshot_the_previous_state_and_restore_it() {
    let app = app("revisions", &[]);
    app.scope(async || {
        let mut p = post("Original title", PostStatus::Draft).await;
        update!(p {
            title: t("Updated title"),
        })
        .await?;
        let owner = p.morph();
        assert_eq!(owner.revisions().count().await?, 1);
        let revision = owner.revisions().first().await?.unwrap();
        assert_eq!(revision.data["title"]["en"], "Original title");
        assert!(revision.data.get("body").is_none());
        assert_eq!(revision.revisionable(), owner);

        p.restore_revision(revision.id).await?;
        let fresh = Post::find(p.id).await?.unwrap();
        assert_eq!(fresh.title.get("en"), Some("Original title"));
        assert_eq!(owner.revisions().count().await?, 2);

        let other = post("Other", PostStatus::Draft).await;
        let err = p
            .restore_revision(other.morph().id + 999)
            .await
            .unwrap_err();
        assert_eq!(err.status(), 404);
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn no_revision_when_tracked_fields_are_unchanged() {
    let app = app("no-revision", &[]);
    app.scope(async || {
        let mut pg = page("Same", PageStatus::Draft, None).await;
        let title = pg.title.clone();
        update!(pg { title }).await?;
        assert_eq!(pg.morph().revisions().count().await?, 0);

        update!(pg {
            status: PageStatus::Published,
        })
        .await?;
        let revision = pg.morph().revisions().first().await?.unwrap();
        assert_eq!(revision.data["status"], "draft");
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn seo_is_filled_and_replaced_through_the_morph() {
    let app = app("seo", &[]);
    app.scope(async || {
        let p = post("Hello", PostStatus::Draft).await;
        let owner = p.morph();
        assert!(owner.seo().await?.is_none());
        owner
            .fill_seo(SeoData {
                meta_title: Some(t("Custom title")),
                meta_description: Some(t("Custom description")),
                canonical_url: Some("https://example.com/post".into()),
                ..SeoData::default()
            })
            .await?;
        let seo = owner.seo().await?.unwrap();
        assert_eq!(
            seo.meta_title.as_ref().unwrap().translate("en"),
            Some("Custom title")
        );
        assert_eq!(
            seo.canonical_url.as_deref(),
            Some("https://example.com/post")
        );
        assert_eq!(seo.seoable(), owner);

        owner
            .fill_seo(SeoData {
                meta_title: Some(t("New")),
                ..SeoData::default()
            })
            .await?;
        let again = owner.seo().await?.unwrap();
        assert_eq!(again.id, seo.id);
        assert_eq!(again.canonical_url, None);
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn menus_order_root_items_nest_children_and_link_models() {
    let app = app("menus", &[]);
    app.scope(async || {
        let menu = create!(Menu {
            name: "Main",
            slug: "main",
        })
        .await?;
        let item = async |label: &str, url: &str, order: i32, parent_id: Option<i64>| {
            create!(MenuItem {
                menu_id: menu.id,
                label: (t(label)),
                url,
                order,
                parent_id,
            })
            .await
            .unwrap()
        };
        let second = item("Second", "/second", 2, None).await;
        let first = item("First", "/first", 1, None).await;
        let child = item("Child", "/first/child", 1, Some(first.id)).await;
        assert_eq!(first.target, "_self");

        let roots = menu.root_items().pluck(MenuItem::id).await?;
        assert_eq!(roots, [first.id, second.id]);
        assert_eq!(first.children().pluck(MenuItem::id).await?, [child.id]);
        assert_eq!(child.parent().await?.unwrap().id, first.id);
        assert_eq!(child.menu().await?.unwrap().id, menu.id);

        let mut linked = item("Linked", "", 0, None).await;
        assert_eq!(linked.linkable(), None);
        linked.link_to(Some(&menu.morph())).await?;
        let fresh = MenuItem::find(linked.id).await?.unwrap();
        assert_eq!(fresh.linkable(), Some(menu.morph()));
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn media_collections_keep_a_single_featured_image_and_many_gallery_files() {
    let app = app("media", &[("CMS_MEDIA_DISK", "local")]);
    app.scope(async || {
        let disk = laravel::storage::fake("local")?;
        let p = post("Gallery", PostStatus::Draft).await;
        let owner = p.morph();

        let first = owner
            .add_media("featured_image", "first.jpg", b"one".to_vec())
            .await?;
        let second = owner
            .add_media("featured_image", "second.jpg", b"two".to_vec())
            .await?;
        assert_eq!(owner.media("featured_image").count().await?, 1);
        let featured = owner.first_media("featured_image").await?.unwrap();
        assert_eq!(featured.file_name, "second.jpg");
        assert_eq!(featured.mime_type, "image/jpeg");
        assert_eq!(featured.size, 3);
        assert!(!disk.exists(first.path.as_deref().unwrap()).await?);
        assert!(disk.exists(second.path.as_deref().unwrap()).await?);

        owner.add_media("gallery", "one.png", b"1".to_vec()).await?;
        owner
            .add_media("gallery", "two.webp", b"2".to_vec())
            .await?;
        assert_eq!(owner.media("gallery").count().await?, 2);

        let err = owner
            .add_media("gallery", "notes.pdf", b"%PDF".to_vec())
            .await
            .unwrap_err();
        assert_eq!(err.status(), 422);
        owner
            .add_media("attachments", "notes.pdf", b"%PDF".to_vec())
            .await?;

        let gallery = owner.media("gallery").get().await?;
        gallery[0].clone().remove().await?;
        assert_eq!(owner.media("gallery").count().await?, 1);
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn sitemap_lists_published_pages_and_posts() {
    let app = app("sitemap", &[]);
    let out = std::env::temp_dir().join("laravel-rust-cms-sitemap/sitemap.xml");
    let path = out.to_string_lossy().into_owned();
    app.scope(async || {
        page("About & Us", PageStatus::Published, None).await;
        page("Hidden", PageStatus::Draft, None).await;
        post("Hello", PostStatus::Published).await;
        post("Soon", PostStatus::Scheduled).await;

        let xml = sitemap_xml().await?;
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>"));
        assert!(xml.contains("<loc>https://example.com/about &amp; us</loc>"));
        assert!(xml.contains("<loc>https://example.com/blog/hello</loc>"));
        assert!(!xml.contains("hidden") && !xml.contains("soon"));
        assert_eq!(xml.matches("<lastmod>").count(), 2);
        Ok::<(), laravel::Error>(())
    })
    .await
    .unwrap();

    app.command(&format!("cms:generate-sitemap --path={path}"))
        .await
        .assert_successful()
        .assert_error_output_contains("Sitemap generated at");
    let written = std::fs::read_to_string(&out).unwrap();
    assert!(written.contains("<urlset"));
}
