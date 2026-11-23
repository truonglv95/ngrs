//! Port of `@angular/compiler/src/resource_loader.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/resource_loader.ts`

/// Error returned when a [`ResourceLoader`] cannot retrieve a requested URL.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Failed to load resource `{url}`: {message}")]
pub struct ResourceLoaderError {
    /// The URL that failed to load.
    pub url: String,

    /// Human-readable reason for the failure.
    pub message: String,
}

impl ResourceLoaderError {
    /// Creates a new [`ResourceLoaderError`].
    pub fn new(url: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            message: message.into(),
        }
    }
}

/// An interface for retrieving documents by URL that the compiler uses to load templates
/// and external stylesheets.
pub trait ResourceLoader {
    /// Retrieves the contents of the resource at `url`.
    fn get(&self, url: &str) -> Result<String, ResourceLoaderError>;
}

impl<T: ResourceLoader + ?Sized> ResourceLoader for &T {
    fn get(&self, url: &str) -> Result<String, ResourceLoaderError> {
        (**self).get(url)
    }
}

impl<T: ResourceLoader + ?Sized> ResourceLoader for Box<T> {
    fn get(&self, url: &str) -> Result<String, ResourceLoaderError> {
        (**self).get(url)
    }
}

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use super::{ResourceLoader, ResourceLoaderError};

    struct MapResourceLoader {
        resources: IndexMap<String, String>,
    }

    impl ResourceLoader for MapResourceLoader {
        fn get(&self, url: &str) -> Result<String, ResourceLoaderError> {
            self.resources
                .get(url)
                .cloned()
                .ok_or_else(|| ResourceLoaderError::new(url, "not found"))
        }
    }

    #[test]
    fn loads_existing_resource_and_errors_on_missing() {
        let mut resources = IndexMap::new();
        resources.insert("./app.component.html".to_owned(), "<h1>Hello</h1>".to_owned());
        let loader: Box<dyn ResourceLoader> = Box::new(MapResourceLoader { resources });

        assert_eq!(loader.get("./app.component.html").unwrap(), "<h1>Hello</h1>");

        let err = loader.get("./missing.html").unwrap_err();
        assert_eq!(err, ResourceLoaderError::new("./missing.html", "not found"));
        assert_eq!(
            err.to_string(),
            "Failed to load resource `./missing.html`: not found"
        );
    }
}
