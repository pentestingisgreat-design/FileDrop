//! Extension based categorization driven by user configuration.

use std::collections::HashMap;
use std::path::Path;

use crate::config::{OrganizerConfig, OTHER_CATEGORY};
use crate::util::normalize_extension;

#[derive(Debug, Clone)]
pub struct Categorizer {
    by_extension: HashMap<String, String>,
    fallback: String,
}

impl Categorizer {
    pub fn from_config(config: &OrganizerConfig) -> Self {
        let mut by_extension = HashMap::new();
        for (category, extensions) in &config.categories {
            for ext in extensions {
                by_extension
                    .entry(normalize_extension(ext))
                    .or_insert_with(|| category.clone());
            }
        }
        let fallback = if config.categories.contains_key(OTHER_CATEGORY) {
            OTHER_CATEGORY.to_string()
        } else {
            config
                .categories
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| OTHER_CATEGORY.to_string())
        };
        Self {
            by_extension,
            fallback,
        }
    }

    /// Category for a file path. Extension matching is case-insensitive.
    /// Files without an extension (including dotfiles such as `.bashrc`) go to
    /// the fallback category.
    pub fn category_for(&self, path: &Path) -> String {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(normalize_extension)
            .unwrap_or_default();
        if ext.is_empty() {
            return self.fallback.clone();
        }
        self.by_extension
            .get(&ext)
            .cloned()
            .unwrap_or_else(|| self.fallback.clone())
    }

    pub fn fallback(&self) -> &str {
        &self.fallback
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn categorizer() -> Categorizer {
        Categorizer::from_config(&OrganizerConfig::default())
    }

    #[test]
    fn categorizes_by_known_extension() {
        let c = categorizer();
        assert_eq!(c.category_for(Path::new("report.pdf")), "Documents");
        assert_eq!(c.category_for(Path::new("photo.JPG")), "Images");
        assert_eq!(c.category_for(Path::new("clip.mkv")), "Videos");
        assert_eq!(c.category_for(Path::new("song.flac")), "Audio");
        assert_eq!(c.category_for(Path::new("bundle.tar.gz")), "Archives");
        assert_eq!(c.category_for(Path::new("app.AppImage")), "Installers");
        assert_eq!(c.category_for(Path::new("main.rs")), "Code");
    }

    #[test]
    fn unknown_and_missing_extensions_use_other() {
        let c = categorizer();
        assert_eq!(c.category_for(Path::new("mystery.xyz")), "Other");
        assert_eq!(c.category_for(Path::new("README")), "Other");
        assert_eq!(c.category_for(Path::new(".bashrc")), "Other");
    }

    #[test]
    fn custom_categories_are_respected() {
        let mut config = OrganizerConfig::default();
        config.categories.insert(
            "Models".to_string(),
            vec!["gguf".to_string(), "safetensors".to_string()],
        );
        let c = Categorizer::from_config(&config);
        assert_eq!(c.category_for(Path::new("weights.gguf")), "Models");
    }
}
