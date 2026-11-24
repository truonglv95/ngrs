//! Resource loader trait and context types for Angular decorator handlers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/api.ts`.

use std::rc::Rc;
use std::sync::Arc;

use ngrs_compiler::resource_loader::{
    ResourceLoader as CompilerResourceLoader, ResourceLoaderError,
};

pub use crate::resource::{ComponentResourceType, ResourceLoaderContext};
use crate::resource::{AdapterResourceLoader, ResourceHost};

/// Resolves, preloads, preprocesses, and loads external/inline component resource files referenced
/// in `@Component` metadata (`templateUrl`, `styleUrls`, `styleUrl`, `styles`, `template`).
///
/// Mirrors `ResourceLoader` in `@angular/compiler-cli/src/ngtsc/annotations/common/src/api.ts`.
pub trait ResourceLoader {
    /// Returns `true` if this resource loader supports asynchronous preloading.
    fn can_preload(&self) -> bool;

    /// Returns `true` if this resource loader supports inline resource preprocessing.
    fn can_preprocess(&self) -> bool;

    /// Resolves `file` relative to `base_path` (the containing `.ts` file).
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, ResourceLoaderError>;

    /// Preloads and caches the resource at `resolved_url`, returning `Ok(true)` if newly loaded or
    /// `Ok(false)` if already cached.
    fn preload(
        &self,
        resolved_url: &str,
        context: &ResourceLoaderContext,
    ) -> Result<bool, ResourceLoaderError>;

    /// Preprocesses inline resource `data` (e.g. inline component styles).
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, ResourceLoaderError>;

    /// Synchronously loads the contents of `resolved_url` (from preload cache or host).
    fn load(&self, resolved_url: &str) -> Result<String, ResourceLoaderError>;
}

impl<H: ResourceHost> ResourceLoader for AdapterResourceLoader<H> {
    fn can_preload(&self) -> bool {
        Self::can_preload(self)
    }

    fn can_preprocess(&self) -> bool {
        Self::can_preprocess(self)
    }

    fn resolve(&self, file: &str, base_path: &str) -> Result<String, ResourceLoaderError> {
        Self::resolve(self, file, base_path)
    }

    fn preload(
        &self,
        resolved_url: &str,
        context: &ResourceLoaderContext,
    ) -> Result<bool, ResourceLoaderError> {
        Self::preload(self, resolved_url, context)
    }

    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, ResourceLoaderError> {
        Self::preprocess_inline(self, data, context)
    }

    fn load(&self, resolved_url: &str) -> Result<String, ResourceLoaderError> {
        CompilerResourceLoader::get(self, resolved_url)
    }
}

impl<T: ResourceLoader + ?Sized> ResourceLoader for &T {
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_preprocess(&self) -> bool {
        (**self).can_preprocess()
    }
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, ResourceLoaderError> {
        (**self).resolve(file, base_path)
    }
    fn preload(
        &self,
        resolved_url: &str,
        context: &ResourceLoaderContext,
    ) -> Result<bool, ResourceLoaderError> {
        (**self).preload(resolved_url, context)
    }
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, ResourceLoaderError> {
        (**self).preprocess_inline(data, context)
    }
    fn load(&self, resolved_url: &str) -> Result<String, ResourceLoaderError> {
        (**self).load(resolved_url)
    }
}

impl<T: ResourceLoader + ?Sized> ResourceLoader for Box<T> {
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_preprocess(&self) -> bool {
        (**self).can_preprocess()
    }
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, ResourceLoaderError> {
        (**self).resolve(file, base_path)
    }
    fn preload(
        &self,
        resolved_url: &str,
        context: &ResourceLoaderContext,
    ) -> Result<bool, ResourceLoaderError> {
        (**self).preload(resolved_url, context)
    }
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, ResourceLoaderError> {
        (**self).preprocess_inline(data, context)
    }
    fn load(&self, resolved_url: &str) -> Result<String, ResourceLoaderError> {
        (**self).load(resolved_url)
    }
}

impl<T: ResourceLoader + ?Sized> ResourceLoader for Rc<T> {
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_preprocess(&self) -> bool {
        (**self).can_preprocess()
    }
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, ResourceLoaderError> {
        (**self).resolve(file, base_path)
    }
    fn preload(
        &self,
        resolved_url: &str,
        context: &ResourceLoaderContext,
    ) -> Result<bool, ResourceLoaderError> {
        (**self).preload(resolved_url, context)
    }
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, ResourceLoaderError> {
        (**self).preprocess_inline(data, context)
    }
    fn load(&self, resolved_url: &str) -> Result<String, ResourceLoaderError> {
        (**self).load(resolved_url)
    }
}

impl<T: ResourceLoader + ?Sized> ResourceLoader for Arc<T> {
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_preprocess(&self) -> bool {
        (**self).can_preprocess()
    }
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, ResourceLoaderError> {
        (**self).resolve(file, base_path)
    }
    fn preload(
        &self,
        resolved_url: &str,
        context: &ResourceLoaderContext,
    ) -> Result<bool, ResourceLoaderError> {
        (**self).preload(resolved_url, context)
    }
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, ResourceLoaderError> {
        (**self).preprocess_inline(data, context)
    }
    fn load(&self, resolved_url: &str) -> Result<String, ResourceLoaderError> {
        (**self).load(resolved_url)
    }
}

/// Resource loader stub that rejects external resource resolution and passes inline resources
/// through unchanged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NoopResourceLoader;

impl ResourceLoader for NoopResourceLoader {
    fn can_preload(&self) -> bool {
        false
    }

    fn can_preprocess(&self) -> bool {
        false
    }

    fn resolve(&self, file: &str, _base_path: &str) -> Result<String, ResourceLoaderError> {
        Err(ResourceLoaderError::new(
            file,
            format!("Resource loading is not configured (cannot resolve `{file}`)."),
        ))
    }

    fn preload(
        &self,
        resolved_url: &str,
        _context: &ResourceLoaderContext,
    ) -> Result<bool, ResourceLoaderError> {
        Err(ResourceLoaderError::new(
            resolved_url,
            format!("Preloading is not supported (cannot preload `{resolved_url}`)."),
        ))
    }

    fn preprocess_inline(
        &self,
        data: &str,
        _context: &ResourceLoaderContext,
    ) -> Result<String, ResourceLoaderError> {
        Ok(data.to_owned())
    }

    fn load(&self, resolved_url: &str) -> Result<String, ResourceLoaderError> {
        Err(ResourceLoaderError::new(
            resolved_url,
            format!("Resource loading is not configured (cannot load `{resolved_url}`)."),
        ))
    }
}
