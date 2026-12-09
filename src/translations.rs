//! Replaces spatie/laravel-translatable: a JSON column holding a locale → text map, the same
//! `{"en": "..", "pt_BR": ".."}` the PHP package stores, so a database shared with it reads alike.

use std::collections::BTreeMap;

use laravel::db;
use serde::{Deserialize, Serialize};

/// The value of a translatable column.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, db::Json)]
#[serde(transparent)]
pub struct Translations(pub BTreeMap<String, String>);

impl Translations {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The text stored for exactly `locale`.
    #[must_use]
    pub fn get(&self, locale: &str) -> Option<&str> {
        self.0.get(locale).map(String::as_str)
    }

    /// Stores `value` for `locale`, replacing the previous one.
    pub fn set(&mut self, locale: impl Into<String>, value: impl Into<String>) -> &mut Self {
        self.0.insert(locale.into(), value.into());
        self
    }

    /// [`set`](Self::set), by value.
    #[must_use]
    pub fn with(mut self, locale: impl Into<String>, value: impl Into<String>) -> Self {
        self.set(locale, value);
        self
    }

    /// Removes `locale`.
    pub fn forget(&mut self, locale: &str) -> &mut Self {
        self.0.remove(locale);
        self
    }

    /// The locales that have a value.
    #[must_use]
    pub fn locales(&self) -> Vec<&str> {
        self.0.keys().map(String::as_str).collect()
    }

    /// `locale`, else `fallback`, else any non-empty value.
    #[must_use]
    pub fn translate_with(&self, locale: &str, fallback: &str) -> Option<&str> {
        let filled = |l: &str| self.get(l).filter(|v| !v.is_empty());
        filled(locale)
            .or_else(|| filled(fallback))
            .or_else(|| self.0.values().map(String::as_str).find(|v| !v.is_empty()))
    }

    /// [`translate_with`](Self::translate_with) the configured `APP_FALLBACK_LOCALE`.
    ///
    /// # Panics
    ///
    /// Outside an application context with the provider.
    #[must_use]
    pub fn translate(&self, locale: &str) -> Option<&str> {
        let fallback = crate::settings().fallback_locale;
        self.translate_with(locale, &fallback)
    }
}

impl<const N: usize> From<[(&str, &str); N]> for Translations {
    fn from(pairs: [(&str, &str); N]) -> Self {
        Self(
            pairs
                .into_iter()
                .map(|(l, v)| (l.to_owned(), v.to_owned()))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Translations;

    #[test]
    fn falls_back_to_the_fallback_then_any_value() {
        let t = Translations::from([("en", "Home"), ("pt", "Início"), ("de", "")]);
        assert_eq!(t.translate_with("pt", "en"), Some("Início"));
        assert_eq!(t.translate_with("de", "en"), Some("Home"));
        assert_eq!(t.translate_with("fr", "es"), Some("Home"));
        assert_eq!(Translations::new().translate_with("en", "en"), None);
        assert_eq!(t.locales(), ["de", "en", "pt"]);
        assert_eq!(
            serde_json::to_string(&t).unwrap(),
            r#"{"de":"","en":"Home","pt":"Início"}"#
        );
    }
}
