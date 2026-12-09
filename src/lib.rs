//! A backend CMS for Laravel for Rust.
//!
//! Translatable pages and posts, a category tree and tags, threaded comments with moderation,
//! revisions taken before every update, SEO metadata, media collections, navigation menus and a
//! `cms:generate-sitemap` command. No routes or UI: the app (or an admin panel) builds on the
//! models and functions here.

mod concerns;
mod media;
mod models;
mod sitemap;
mod translations;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use serde::{Deserialize, Serialize};

pub use concerns::{Morphable, NewComment, Ref, SeoData};
pub use media::MediaCollection;
pub use models::{Category, Comment, Media, Menu, MenuItem, Page, Post, Revision, Seo, Tag};
pub use sitemap::{GenerateSitemapCommand, generate_sitemap, sitemap_xml};
pub use translations::Translations;

/// A page's publishing state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum PageStatus {
    #[default]
    Draft,
    Published,
}

/// A post's publishing state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum PostStatus {
    #[default]
    Draft,
    Published,
    Scheduled,
}

/// A comment's moderation state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum CommentStatus {
    #[default]
    Pending,
    Approved,
    Spam,
}

/// Package config, read from env by [`CmsServiceProvider`]. Change it after the env in the app's
/// config (for example to add media collections).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CmsConfig {
    /// `APP_AVAILABLE_LOCALES` (comma list), else `[APP_LOCALE]`, else `["en"]`.
    pub locales: Vec<String>,
    /// `APP_LOCALE`, default `en`: the locale the sitemap reads slugs in.
    pub locale: String,
    /// `APP_FALLBACK_LOCALE`, default `en`: used when a translation is missing.
    pub fallback_locale: String,
    /// `CMS_SITEMAP_PATH`, default `public/sitemap.xml`.
    pub sitemap_path: String,
    /// `CMS_SITEMAP_PAGE_URL`, default `/{slug}`; `false` leaves pages out of the sitemap.
    pub sitemap_page_url: Option<String>,
    /// `CMS_SITEMAP_POST_URL`, default `/blog/{slug}`; `false` leaves posts out of the sitemap.
    pub sitemap_post_url: Option<String>,
    /// `CMS_MEDIA_DISK`, default `public`.
    pub media_disk: String,
    /// Media collections: `featured_image` (single file) and `gallery`, both images only.
    pub media_collections: Vec<MediaCollection>,
}

impl Default for CmsConfig {
    fn default() -> Self {
        let images = [
            "image/jpeg",
            "image/png",
            "image/webp",
            "image/gif",
            "image/svg+xml",
        ]
        .map(str::to_owned)
        .to_vec();
        Self {
            locales: vec!["en".into()],
            locale: "en".into(),
            fallback_locale: "en".into(),
            sitemap_path: "public/sitemap.xml".into(),
            sitemap_page_url: Some("/{slug}".into()),
            sitemap_post_url: Some("/blog/{slug}".into()),
            media_disk: "public".into(),
            media_collections: vec![
                MediaCollection::new("featured_image", true, images.clone()),
                MediaCollection::new("gallery", false, images),
            ],
        }
    }
}

/// The resolved config.
///
/// # Panics
///
/// Outside an application context, or without [`CmsServiceProvider`].
#[must_use]
pub fn settings() -> CmsConfig {
    laravel::config::config().section::<CmsConfig>().clone()
}

fn list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn template(env: &Env, key: &str, default: Option<String>) -> Option<String> {
    match env.get::<String>(key) {
        Some(value) if value.eq_ignore_ascii_case("false") => None,
        Some(value) => Some(value),
        None => default,
    }
}

/// Reads the config, registers the migration and `cms:generate-sitemap`.
pub struct CmsServiceProvider;

impl ServiceProvider for CmsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let d = CmsConfig::default();
        let locale = env.get::<String>("APP_LOCALE").unwrap_or(d.locale);
        config.set(CmsConfig {
            locales: env
                .get::<String>("APP_AVAILABLE_LOCALES")
                .map(|v| list(&v))
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| vec![locale.clone()]),
            locale,
            fallback_locale: env.get("APP_FALLBACK_LOCALE").unwrap_or(d.fallback_locale),
            sitemap_path: env.get("CMS_SITEMAP_PATH").unwrap_or(d.sitemap_path),
            sitemap_page_url: template(env, "CMS_SITEMAP_PAGE_URL", d.sitemap_page_url),
            sitemap_post_url: template(env, "CMS_SITEMAP_POST_URL", d.sitemap_post_url),
            media_disk: env.get("CMS_MEDIA_DISK").unwrap_or(d.media_disk),
            media_collections: d.media_collections,
        });
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.commands().add::<GenerateSitemapCommand>();
    }
}

laravel::db::migrations!(fn migrations = "database/migrations");
