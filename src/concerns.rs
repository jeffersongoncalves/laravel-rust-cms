//! The PHP traits (`HasComments`, `HasSeo`, `HasRevisions`, `Categorizable`, `Taggable`), as
//! methods of [`Ref`]: a polymorphic pointer (`*_type` + `*_id`) to any model.

use laravel::db::{self, Builder, Json, Values, col};
use laravel::model::{create, update};
use laravel::time::Timestamp;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::{Category, Comment, CommentStatus, Revision, Seo, Tag, Translations};

/// Points at a row of any model: its morph type and key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ref {
    pub kind: String,
    pub id: i64,
}

/// A model the CMS relations can point at. The package's models implement it with their PHP
/// class names; implement it on app models to comment on, tag or link them.
pub trait Morphable {
    /// The value stored in `*_type` columns.
    const MORPH_TYPE: &'static str;

    fn morph_id(&self) -> i64;

    fn morph(&self) -> Ref {
        Ref::new(Self::MORPH_TYPE, self.morph_id())
    }
}

/// A comment to add with [`Ref::add_comment`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewComment {
    pub parent_id: Option<i64>,
    pub user_id: Option<i64>,
    pub author_name: Option<String>,
    pub author_email: Option<String>,
    pub body: String,
    pub status: CommentStatus,
}

impl NewComment {
    #[must_use]
    pub fn new(body: impl Into<String>) -> Self {
        Self {
            body: body.into(),
            ..Self::default()
        }
    }
}

/// The values [`Ref::fill_seo`] writes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeoData {
    pub meta_title: Option<Translations>,
    pub meta_description: Option<Translations>,
    pub meta_image: Option<String>,
    pub canonical_url: Option<String>,
}

fn pivot(table: &str, morph: &str, owner: &Ref) -> Builder {
    db::table(table)
        .filter(col(format!("{morph}_type")).eq(owner.kind.clone()))
        .filter(col(format!("{morph}_id")).eq(owner.id))
}

impl Ref {
    #[must_use]
    pub fn new(kind: impl Into<String>, id: i64) -> Self {
        Self {
            kind: kind.into(),
            id,
        }
    }

    /// Every comment on the model.
    pub fn comments(&self) -> Builder<Comment> {
        Comment::query().filter(
            Comment::commentable_type.eq(self.kind.clone()) & Comment::commentable_id.eq(self.id),
        )
    }

    /// The approved comments.
    pub fn approved_comments(&self) -> Builder<Comment> {
        self.comments()
            .filter(Comment::status.eq(CommentStatus::Approved))
    }

    /// Adds a comment.
    ///
    /// # Errors
    ///
    /// When the insert fails.
    pub async fn add_comment(&self, comment: NewComment) -> laravel::Result<Comment> {
        create!(Comment {
            commentable_type: self.kind.clone(),
            commentable_id: self.id,
            parent_id: comment.parent_id,
            user_id: comment.user_id,
            author_name: comment.author_name,
            author_email: comment.author_email,
            body: comment.body,
            status: comment.status,
        })
        .await
    }

    /// The model's SEO metadata.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn seo(&self) -> laravel::Result<Option<Seo>> {
        Seo::query()
            .filter(Seo::seoable_type.eq(self.kind.clone()) & Seo::seoable_id.eq(self.id))
            .first()
            .await
    }

    /// Creates or replaces the model's SEO metadata.
    ///
    /// # Errors
    ///
    /// When the write fails.
    pub async fn fill_seo(&self, data: SeoData) -> laravel::Result<Seo> {
        let SeoData {
            meta_title,
            meta_description,
            meta_image,
            canonical_url,
        } = data;
        if let Some(mut seo) = self.seo().await? {
            update!(seo {
                meta_title,
                meta_description,
                meta_image,
                canonical_url,
            })
            .await?;
            return Ok(seo);
        }
        create!(Seo {
            seoable_type: self.kind.clone(),
            seoable_id: self.id,
            meta_title,
            meta_description,
            meta_image,
            canonical_url,
        })
        .await
    }

    /// The model's revisions, newest first.
    pub fn revisions(&self) -> Builder<Revision> {
        Revision::query()
            .filter(
                Revision::revisionable_type.eq(self.kind.clone())
                    & Revision::revisionable_id.eq(self.id),
            )
            .order_by(Revision::created_at.desc())
            .order_by(Revision::id.desc())
    }

    /// The model's categories.
    ///
    /// # Errors
    ///
    /// When a query fails.
    pub async fn categories(&self) -> laravel::Result<Vec<Category>> {
        let ids: Vec<i64> = pivot("cms_categorizables", "categorizable", self)
            .pluck("category_id")
            .await?;
        Category::query()
            .filter(Category::id.is_in(ids))
            .order_by(Category::id.asc())
            .get()
            .await
    }

    /// Attaches a category.
    ///
    /// # Errors
    ///
    /// When the insert fails (already attached included).
    pub async fn attach_category(&self, category_id: i64) -> laravel::Result<()> {
        attach(
            "cms_categorizables",
            "category_id",
            "categorizable",
            self,
            category_id,
        )
        .await
    }

    /// Detaches a category.
    ///
    /// # Errors
    ///
    /// When the delete fails.
    pub async fn detach_category(&self, category_id: i64) -> laravel::Result<()> {
        pivot("cms_categorizables", "categorizable", self)
            .filter(col("category_id").eq(category_id))
            .delete()
            .await
            .map(|_| ())
    }

    /// The model's tags.
    ///
    /// # Errors
    ///
    /// When a query fails.
    pub async fn tags(&self) -> laravel::Result<Vec<Tag>> {
        let ids: Vec<i64> = pivot("cms_taggables", "taggable", self)
            .pluck("tag_id")
            .await?;
        Tag::query()
            .filter(Tag::id.is_in(ids))
            .order_by(Tag::id.asc())
            .get()
            .await
    }

    /// Attaches a tag.
    ///
    /// # Errors
    ///
    /// When the insert fails (already attached included).
    pub async fn attach_tag(&self, tag_id: i64) -> laravel::Result<()> {
        attach("cms_taggables", "tag_id", "taggable", self, tag_id).await
    }

    /// Detaches a tag.
    ///
    /// # Errors
    ///
    /// When the delete fails.
    pub async fn detach_tag(&self, tag_id: i64) -> laravel::Result<()> {
        pivot("cms_taggables", "taggable", self)
            .filter(col("tag_id").eq(tag_id))
            .delete()
            .await
            .map(|_| ())
    }
}

async fn attach(table: &str, key: &str, morph: &str, owner: &Ref, id: i64) -> laravel::Result<()> {
    let now = Timestamp::now();
    db::table(table)
        .insert(
            Values::new()
                .set(key, id)
                .set(format!("{morph}_type"), owner.kind.clone())
                .set(format!("{morph}_id"), owner.id)
                .set("created_at", now)
                .set("updated_at", now),
        )
        .await
        .map(|_| ())
}

pub(crate) async fn record_revision(
    kind: &str,
    id: i64,
    data: Map<String, Value>,
) -> laravel::Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    let data = Json(data);
    create!(Revision {
        revisionable_type: kind,
        revisionable_id: id,
        data,
    })
    .await
    .map(|_| ())
}

pub(crate) fn restorable<T: DeserializeOwned + Clone>(
    data: &Map<String, Value>,
    key: &str,
    current: &T,
) -> laravel::Result<T> {
    data.get(key).map_or_else(
        || Ok(current.clone()),
        |value| serde_json::from_value(value.clone()).map_err(Into::into),
    )
}
