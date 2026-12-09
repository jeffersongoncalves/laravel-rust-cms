//! Replaces spatie/laravel-medialibrary with a `cms_media` table of storage paths: collections
//! (single file or many, accepted MIME types) on any [`Ref`], files on a `laravel::storage` disk.

use laravel::model::{create, update};

use crate::{Media, Ref, settings};

/// A media collection: `single` keeps only the latest file; `accepts` lists the MIME types
/// (exact matches, empty = anything).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaCollection {
    pub name: String,
    pub single: bool,
    pub accepts: Vec<String>,
}

impl MediaCollection {
    #[must_use]
    pub fn new(name: impl Into<String>, single: bool, accepts: Vec<String>) -> Self {
        Self {
            name: name.into(),
            single,
            accepts,
        }
    }
}

// ponytail: MIME from the extension, like a browser upload's type; sniff the bytes if needed.
fn mime_type(file_name: &str) -> &'static str {
    let ext = file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    }
}

impl Media {
    /// The file's URL on its disk.
    ///
    /// # Errors
    ///
    /// An unknown disk, or one that can't build URLs.
    pub async fn url(&self) -> laravel::Result<String> {
        let path = self.path.as_deref().unwrap_or_default();
        laravel::storage::disk(&self.disk)?.url(path).await
    }

    /// Deletes the row and the file.
    ///
    /// # Errors
    ///
    /// When the file or the row can't be deleted.
    pub async fn remove(self) -> laravel::Result<()> {
        if let Some(path) = &self.path {
            laravel::storage::disk(&self.disk)?.delete(path).await?;
        }
        self.delete().await
    }
}

impl Ref {
    /// Stores a file in a collection. In a `single` collection the previous files are removed.
    ///
    /// # Errors
    ///
    /// `422` when the collection doesn't accept the file's type; a failed write.
    pub async fn add_media(
        &self,
        collection: &str,
        file_name: &str,
        contents: impl Into<Vec<u8>>,
    ) -> laravel::Result<Media> {
        let config = settings();
        let rules = config
            .media_collections
            .iter()
            .find(|c| c.name == collection);
        let mime = mime_type(file_name);
        if let Some(rules) = rules
            && !rules.accepts.is_empty()
            && !rules.accepts.iter().any(|a| a == mime)
        {
            return Err(laravel::abort_with(
                422,
                format!("The {collection} collection does not accept {mime} files."),
            ));
        }
        let contents = contents.into();
        let order = self.media(collection).count().await?;
        let mut media = create!(Media {
            model_type: self.kind.clone(),
            model_id: self.id,
            collection_name: collection,
            disk: config.media_disk.clone(),
            file_name,
            mime_type: mime,
            size: i64::try_from(contents.len()).unwrap_or(i64::MAX),
            order_column: i32::try_from(order).unwrap_or(i32::MAX),
        })
        .await?;
        let path = format!("cms/{}/{file_name}", media.id);
        laravel::storage::disk(&config.media_disk)?
            .put(&path, contents)
            .await?;
        update!(media { path: Some(path) }).await?;
        if rules.is_some_and(|r| r.single) {
            let older = self
                .media(collection)
                .filter(Media::id.ne(media.id))
                .get()
                .await?;
            for old in older {
                old.remove().await?;
            }
        }
        Ok(media)
    }

    /// The files of a collection, in order.
    pub fn media(&self, collection: &str) -> laravel::db::Builder<Media> {
        Media::query()
            .filter(
                Media::model_type.eq(self.kind.clone())
                    & Media::model_id.eq(self.id)
                    & Media::collection_name.eq(collection.to_owned()),
            )
            .order_by(Media::order_column.asc())
            .order_by(Media::id.asc())
    }

    /// The first file of a collection.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn first_media(&self, collection: &str) -> laravel::Result<Option<Media>> {
        self.media(collection).first().await
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn mime_from_extension() {
        assert_eq!(super::mime_type("a.JPG"), "image/jpeg");
        assert_eq!(super::mime_type("noext"), "application/octet-stream");
    }
}
