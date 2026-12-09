![Laravel Rust CMS](banners/laravel-rust-cms.png)

# Laravel Rust CMS

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-cms?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-cms/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-cms/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-cms/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-cms?style=flat-square)](LICENSE.md)

A backend CMS for [Laravel for Rust](https://laravel.com/rust). It covers:

- **Pages** (a parent/child tree) and **posts**, with translatable title, slug, body and excerpt, a status and a `published()` scope.
- **Categories** (a tree) and **tags**, attached to any model.
- **Comments** on any model, threaded, with moderation (`pending`, `approved`, `spam`).
- **Revisions:** before every update of a page or post, the previous values of the changed columns are stored; `restore_revision` writes them back.
- **SEO metadata** (translatable title and description, image, canonical URL) for any model.
- **Media collections** (`featured_image` keeps one file, `gallery` many) for any model, stored on a `laravel::storage` disk.
- **Navigation menus** with ordered, nested items that point at a URL or at any model.
- **A sitemap** of published pages and posts: `cms:generate-sitemap`.

Backend only: models, migrations and functions, no routes or UI.

Rust port of [jeffersongoncalves/laravel-cms](https://github.com/jeffersongoncalves/laravel-cms).

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
jeffersongoncalves-laravel-rust-cms = "0.1"
```

```rust
use laravel_rust_cms::CmsServiceProvider;

.with_providers(|providers| {
    providers.add(CmsServiceProvider);
})
```

Run `migrate`. The tables are prefixed with `cms_` and match the PHP package's (plus `cms_media`).

## Configuration

| Env | Default |
|---|---|
| `APP_AVAILABLE_LOCALES` | `APP_LOCALE` (comma separated): the content locales |
| `APP_LOCALE` | `en`: the locale the sitemap reads slugs in |
| `APP_FALLBACK_LOCALE` | `en`: used when a translation is missing |
| `CMS_SITEMAP_PATH` | `public/sitemap.xml` |
| `CMS_SITEMAP_PAGE_URL` | `/{slug}` (`false` leaves pages out) |
| `CMS_SITEMAP_POST_URL` | `/blog/{slug}` (`false` leaves posts out) |
| `CMS_MEDIA_DISK` | `public` |

Relative sitemap URLs are joined to `APP_URL`. The media collections are a field of `CmsConfig` (`MediaCollection { name, single, accepts }`), which you can change in your app's config.

## Usage

### Translations

Translatable columns are `Translations`: a JSON locale → text map, stored exactly as spatie/laravel-translatable stores it (`{"en": "Home", "pt": "Início"}`), so a database shared with the PHP app reads the same.

```rust
use laravel::model::create;
use laravel_rust_cms::*;

let title = Translations::from([("en", "Home"), ("pt", "Início")]);
let page = create!(Page {
    title,
    slug: (Translations::from([("en", "home"), ("pt", "inicio")])),
    body: (Translations::new().with("en", "<p>Hi</p>")),
})
.await?;

page.title.get("pt");        // Some("Início"), exact locale
page.title.translate("fr");  // Some("Home"): fr → APP_FALLBACK_LOCALE → any non-empty value
page.title.locales();        // ["en", "pt"]
```

### Pages and posts

```rust
let live = Post::query().filter(Post::published()).get().await?;   // published, published_at empty or past
let children = page.children().get().await?;
let parent = page.parent().await?;
```

### Relations on any model

Categories, tags, comments, SEO and media hang off a `Ref` (a `*_type` + `*_id` pair). The package's models implement `Morphable` with their PHP class names (`JeffersonGoncalves\Cms\Models\Post`), so rows the PHP package wrote resolve the same. Implement `Morphable` on your own models to use them there too.

```rust
let post_ref = post.morph();

post_ref.attach_category(category.id).await?;
post_ref.attach_tag(tag.id).await?;
post_ref.categories().await?;
post_ref.detach_tag(tag.id).await?;

let comment = post_ref
    .add_comment(NewComment {
        author_name: Some("Jane".into()),
        status: CommentStatus::Approved,
        ..NewComment::new("Great post!")
    })
    .await?;
post_ref.approved_comments().count().await?;
comment.replies().get().await?;

post_ref
    .fill_seo(SeoData {
        meta_title: Some(Translations::from([("en", "Custom title")])),
        canonical_url: Some("https://example.com/post".into()),
        ..SeoData::default()
    })
    .await?;
post_ref.seo().await?;
```

### Revisions

Updating a page or post through the model (`update!`) stores the previous values of the changed tracked columns (the PHP `$fillable` ones) in `cms_revisions`. Unchanged values store nothing.

```rust
update!(post { title: Translations::from([("en", "New title")]) }).await?;

let revision = post.morph().revisions().first().await?.unwrap();   // newest first
revision.data["title"]["en"];                                       // "Old title"
post.restore_revision(revision.id).await?;                          // 404 if it isn't this post's
```

Query updates (`Post::query().update()`) run no hooks, so they take no revision.

### Media

```rust
let media = post.morph().add_media("featured_image", "cover.jpg", bytes).await?;
media.url().await?;
post.morph().media("gallery").get().await?;
post.morph().first_media("featured_image").await?;
media.remove().await?;   // the row and the file
```

A `single` collection keeps only the latest file; a type outside `accepts` is a `422`. The type comes from the file extension.

### Menus

```rust
let menu = create!(Menu { name: "Main", slug: "main" }).await?;
let item = create!(MenuItem { menu_id: menu.id, label: (Translations::from([("en", "Home")])), url: "/" }).await?;
menu.root_items().get().await?;            // by `order`
item.children().get().await?;
item.link_to(Some(&page.morph())).await?;   // or any Morphable
item.linkable();                            // Some(Ref)
```

### Sitemap

```bash
cargo run -- cms:generate-sitemap
cargo run -- cms:generate-sitemap --path=/var/www/public/sitemap.xml
```

Or `sitemap_xml().await?` for the XML, `generate_sitemap(None).await?` to write it.

## Differences from the PHP package

- **No spatie packages.** Translations are the same JSON column, without the model magic (`$page->title` in the app locale): call `translate(locale)`. Media is a `cms_media` table of storage paths instead of spatie's `media` table, and there are **no image conversions** (the PHP `thumb` 300×300 crop); generate thumbnails in the app if you need them. The sitemap XML is written by hand (same `loc`, `lastmod`, `changefreq`, `priority`).
- **Revisions** are taken by the model's `updating` hook like in PHP, but `user_id` is not filled (there is no `auth()->id()` outside a request): set it on the row if you need it.
- **Polymorphic relations** are `Ref` methods (`post.morph().comments()`) instead of traits; the pivot tables and `*_type` values are the PHP ones.
- **No model swapping or table prefix setting:** the models are fixed and the prefix is `cms_`. No factories ship with the crate.
- **Sitemap URLs** are templates (`/blog/{slug}`) instead of closures in the config.
- `fill_seo` writes all four columns (a `None` clears one); PHP's `updateOrCreate` only writes the keys you pass.
- Errors are `laravel::Result` (`404` for a revision of another model, `422` for a rejected media type).

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). Please see [License File](LICENSE.md) for more information.
