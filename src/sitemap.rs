//! Replaces spatie/laravel-sitemap: the `<urlset>` of published pages and posts, written by hand.

use std::fmt::Write as _;
use std::path::Path;

use laravel::console::{Console, clap};
use laravel::time::Timestamp;

use crate::{Page, Post, Translations, settings};

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn location(template: &str, slug: &Translations, locale: &str, fallback: &str) -> String {
    let slug = slug.translate_with(locale, fallback).unwrap_or_default();
    let path = template.replace("{slug}", slug.trim_start_matches('/'));
    if path.starts_with("http://") || path.starts_with("https://") {
        path
    } else {
        laravel::url::to(&path)
    }
}

/// The sitemap XML of every published page and post (`lastmod` = `updated_at`), with the URL
/// templates of the config (`{slug}` in the app locale).
///
/// # Errors
///
/// When a query fails.
pub async fn sitemap_xml() -> laravel::Result<String> {
    let config = settings();
    let mut urls: Vec<(String, Timestamp)> = Vec::new();
    if let Some(template) = &config.sitemap_page_url {
        for page in Page::query()
            .filter(Page::published())
            .order_by(Page::id.asc())
            .get()
            .await?
        {
            let loc = location(
                template,
                &page.slug,
                &config.locale,
                &config.fallback_locale,
            );
            urls.push((loc, page.updated_at));
        }
    }
    if let Some(template) = &config.sitemap_post_url {
        for post in Post::query()
            .filter(Post::published())
            .order_by(Post::id.asc())
            .get()
            .await?
        {
            let loc = location(
                template,
                &post.slug,
                &config.locale,
                &config.fallback_locale,
            );
            urls.push((loc, post.updated_at));
        }
    }
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for (loc, lastmod) in urls {
        let _ = write!(
            xml,
            "  <url>\n    <loc>{}</loc>\n    <lastmod>{}</lastmod>\n    <changefreq>daily</changefreq>\n    <priority>0.8</priority>\n  </url>\n",
            escape(&loc),
            lastmod.strftime("%Y-%m-%dT%H:%M:%S+00:00"),
        );
    }
    xml.push_str("</urlset>\n");
    Ok(xml)
}

/// Writes [`sitemap_xml`] to `path` (default: the configured `CMS_SITEMAP_PATH`) and returns the
/// path written.
///
/// # Errors
///
/// When a query or the write fails.
pub async fn generate_sitemap(path: Option<&str>) -> laravel::Result<String> {
    let path = path.map_or_else(|| settings().sitemap_path, str::to_owned);
    let xml = sitemap_xml().await?;
    if let Some(dir) = Path::new(&path)
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
    {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, xml)?;
    Ok(path)
}

/// `cms:generate-sitemap [--path=]`.
#[derive(clap::Parser)]
#[command(
    name = "cms:generate-sitemap",
    about = "Generate sitemap.xml from published pages and posts"
)]
pub struct GenerateSitemapCommand {
    /// Output path, defaults to `CMS_SITEMAP_PATH`.
    #[arg(long)]
    path: Option<String>,
}

#[laravel::console::command]
impl GenerateSitemapCommand {
    async fn handle(self, console: &mut Console) -> laravel::Result<()> {
        let path = generate_sitemap(self.path.as_deref()).await?;
        console.info(format!("Sitemap generated at {path}"));
        Ok(())
    }
}
