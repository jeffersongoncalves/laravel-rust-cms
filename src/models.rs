//! The `cms_*` tables.

use laravel::db::{Builder, Condition, Json, any};
use laravel::model::{Changes, Hooks, model, update};
use laravel::time::Timestamp;
use serde_json::{Map, Value};

use crate::concerns::{Morphable, Ref, record_revision, restorable};
use crate::{CommentStatus, PageStatus, PostStatus, Translations};

/// A page. Revisions are taken before every update of a tracked column.
#[model(hooks, table = "cms_pages")]
pub struct Page {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub title: Translations,
    pub slug: Translations,
    pub body: Translations,
    #[default]
    pub status: PageStatus,
    #[default]
    pub order: i32,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A blog post. Revisions are taken before every update of a tracked column.
#[model(hooks, table = "cms_posts")]
pub struct Post {
    pub id: i64,
    pub author_id: Option<i64>,
    pub title: Translations,
    pub slug: Translations,
    pub excerpt: Option<Translations>,
    pub body: Translations,
    #[default]
    pub status: PostStatus,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A node of the category tree.
#[model(table = "cms_categories")]
pub struct Category {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: Translations,
    pub slug: Translations,
    #[default]
    pub order: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A tag.
#[model(table = "cms_tags")]
pub struct Tag {
    pub id: i64,
    pub name: Translations,
    pub slug: Translations,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A comment on any [`Morphable`] model; replies point at their parent.
#[model(table = "cms_comments")]
pub struct Comment {
    pub id: i64,
    pub commentable_type: String,
    pub commentable_id: i64,
    pub parent_id: Option<i64>,
    pub user_id: Option<i64>,
    pub author_name: Option<String>,
    pub author_email: Option<String>,
    pub body: String,
    #[default]
    pub status: CommentStatus,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The values a model's tracked columns had before an update.
#[model(table = "cms_revisions")]
pub struct Revision {
    pub id: i64,
    pub revisionable_type: String,
    pub revisionable_id: i64,
    pub user_id: Option<i64>,
    pub data: Json<Map<String, Value>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// SEO metadata of a [`Morphable`] model (one row per model).
#[model(table = "cms_seo_metas")]
pub struct Seo {
    pub id: i64,
    pub seoable_type: String,
    pub seoable_id: i64,
    pub meta_title: Option<Translations>,
    pub meta_description: Option<Translations>,
    pub meta_image: Option<String>,
    pub canonical_url: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A navigation menu.
#[model(table = "cms_menus")]
pub struct Menu {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub location: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// An entry of a menu: a URL or a link to any [`Morphable`] model.
#[model(table = "cms_menu_items")]
pub struct MenuItem {
    pub id: i64,
    pub menu_id: i64,
    pub parent_id: Option<i64>,
    pub label: Translations,
    pub url: Option<String>,
    pub linkable_type: Option<String>,
    pub linkable_id: Option<i64>,
    #[default]
    pub target: String,
    #[default]
    pub order: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A file of a media collection (see [`Ref::add_media`]).
#[model(table = "cms_media")]
pub struct Media {
    pub id: i64,
    pub model_type: String,
    pub model_id: i64,
    pub collection_name: String,
    pub disk: String,
    pub path: Option<String>,
    pub file_name: String,
    pub mime_type: String,
    pub size: i64,
    #[default]
    pub order_column: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

fn is_live(published_at: Condition, null: Condition) -> Condition {
    any([null, published_at])
}

impl Page {
    /// Scope: published and `published_at` empty or in the past.
    #[must_use]
    pub fn published() -> Condition {
        Self::status.eq(PageStatus::Published)
            & is_live(
                Self::published_at.le(Timestamp::now()),
                Self::published_at.is_null(),
            )
    }

    /// The parent page.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn parent(&self) -> laravel::Result<Option<Self>> {
        match self.parent_id {
            Some(id) => Self::find(id).await,
            None => Ok(None),
        }
    }

    pub fn children(&self) -> Builder<Self> {
        Self::query().filter(Self::parent_id.eq(self.id))
    }
}

impl Post {
    /// Scope: published and `published_at` empty or in the past.
    #[must_use]
    pub fn published() -> Condition {
        Self::status.eq(PostStatus::Published)
            & is_live(
                Self::published_at.le(Timestamp::now()),
                Self::published_at.is_null(),
            )
    }
}

impl Category {
    /// The parent category.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn parent(&self) -> laravel::Result<Option<Self>> {
        match self.parent_id {
            Some(id) => Self::find(id).await,
            None => Ok(None),
        }
    }

    pub fn children(&self) -> Builder<Self> {
        Self::query().filter(Self::parent_id.eq(self.id))
    }
}

impl Comment {
    #[must_use]
    pub fn commentable(&self) -> Ref {
        Ref::new(self.commentable_type.clone(), self.commentable_id)
    }

    /// The comment this one replies to.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn parent(&self) -> laravel::Result<Option<Self>> {
        match self.parent_id {
            Some(id) => Self::find(id).await,
            None => Ok(None),
        }
    }

    pub fn replies(&self) -> Builder<Self> {
        Self::query().filter(Self::parent_id.eq(self.id))
    }
}

impl Revision {
    #[must_use]
    pub fn revisionable(&self) -> Ref {
        Ref::new(self.revisionable_type.clone(), self.revisionable_id)
    }
}

impl Seo {
    #[must_use]
    pub fn seoable(&self) -> Ref {
        Ref::new(self.seoable_type.clone(), self.seoable_id)
    }
}

impl Menu {
    /// Every item, by `order`.
    pub fn items(&self) -> Builder<MenuItem> {
        MenuItem::query()
            .filter(MenuItem::menu_id.eq(self.id))
            .order_by(MenuItem::order.asc())
            .order_by(MenuItem::id.asc())
    }

    /// The top-level items, by `order`.
    pub fn root_items(&self) -> Builder<MenuItem> {
        self.items().filter(MenuItem::parent_id.is_null())
    }
}

impl MenuItem {
    /// The menu.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn menu(&self) -> laravel::Result<Option<Menu>> {
        Menu::find(self.menu_id).await
    }

    /// The parent item.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn parent(&self) -> laravel::Result<Option<Self>> {
        match self.parent_id {
            Some(id) => Self::find(id).await,
            None => Ok(None),
        }
    }

    /// The child items, by `order`.
    pub fn children(&self) -> Builder<Self> {
        Self::query()
            .filter(Self::parent_id.eq(self.id))
            .order_by(Self::order.asc())
            .order_by(Self::id.asc())
    }

    /// The model this item links to.
    #[must_use]
    pub fn linkable(&self) -> Option<Ref> {
        Some(Ref::new(self.linkable_type.clone()?, self.linkable_id?))
    }

    /// Links the item to `target` (or unlinks it with `None`).
    ///
    /// # Errors
    ///
    /// When the update fails.
    pub async fn link_to(&mut self, target: Option<&Ref>) -> laravel::Result<()> {
        let linkable_type = target.map(|t| t.kind.clone());
        let linkable_id = target.map(|t| t.id);
        update!(self {
            linkable_type,
            linkable_id
        })
        .await
    }
}

/// Morph names are the PHP class names, so rows written by the PHP package resolve the same.
macro_rules! morphable {
    ($($model:ident => $class:literal),+ $(,)?) => {$(
        impl Morphable for $model {
            const MORPH_TYPE: &'static str = $class;
            fn morph_id(&self) -> i64 {
                self.id
            }
        }
    )+};
}

morphable!(
    Page => "JeffersonGoncalves\\Cms\\Models\\Page",
    Post => "JeffersonGoncalves\\Cms\\Models\\Post",
    Category => "JeffersonGoncalves\\Cms\\Models\\Category",
    Tag => "JeffersonGoncalves\\Cms\\Models\\Tag",
    Comment => "JeffersonGoncalves\\Cms\\Models\\Comment",
    Menu => "JeffersonGoncalves\\Cms\\Models\\Menu",
    MenuItem => "JeffersonGoncalves\\Cms\\Models\\MenuItem",
);

/// Revisions: the updating hook snapshots the previous values of the tracked (PHP fillable)
/// columns, and `restore_revision` writes a snapshot back.
macro_rules! revisions {
    ($model:ident { $($field:ident),+ $(,)? }) => {
        impl Hooks for $model {
            async fn updating(&mut self, changes: &Changes<Self>) -> laravel::Result<()> {
                let mut data = Map::new();
                $(
                    if changes.has(Self::$field) {
                        data.insert(
                            stringify!($field).to_owned(),
                            serde_json::to_value(changes.old(Self::$field))?,
                        );
                    }
                )+
                record_revision(Self::MORPH_TYPE, self.id, data).await
            }
        }

        impl $model {
            /// Writes back the values a revision of this model holds (taking a new revision of
            /// the current values on the way, as the PHP package does).
            ///
            /// # Errors
            ///
            /// `404` when the revision isn't this model's; a snapshot that doesn't decode; a
            /// failed write.
            pub async fn restore_revision(&mut self, revision_id: i64) -> laravel::Result<()> {
                let revision = Revision::query()
                    .filter(
                        Revision::id.eq(revision_id)
                            & Revision::revisionable_type.eq(Self::MORPH_TYPE)
                            & Revision::revisionable_id.eq(self.id),
                    )
                    .first()
                    .await?
                    .ok_or_else(|| laravel::abort(404))?;
                let data = &revision.data.0;
                $( let $field = restorable(data, stringify!($field), &self.$field)?; )+
                update!(self { $($field),+ }).await
            }
        }
    };
}

revisions!(Page {
    parent_id,
    title,
    slug,
    body,
    status,
    order,
    published_at
});
revisions!(Post {
    author_id,
    title,
    slug,
    excerpt,
    body,
    status,
    published_at
});
