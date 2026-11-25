//! Lazy source-map [`SourceFile`] loader factory (`GetSourceFileFn`, `create_get_source_file`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/get_source_file.ts`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::file_system::AbsoluteFsPath;
use crate::sourcemaps::{SourceFile, SourceFileLoader};

/// Closure returning the source-mapped [`SourceFile`] (or `None`) for the file currently being
/// linked.
///
/// Mirrors `GetSourceFileFn` in `@angular/compiler-cli/linker/src/file_linker/get_source_file.ts`.
pub type GetSourceFileFn = Rc<dyn Fn() -> Option<Arc<SourceFile>>>;

/// Creates a cached [`GetSourceFileFn`] that lazily loads `source_url` with `code` via `loader`,
/// or always returns `None` when `loader` is `None` (source-mapping disabled).
///
/// Mirrors `createGetSourceFile` in
/// `@angular/compiler-cli/linker/src/file_linker/get_source_file.ts`.
pub fn create_get_source_file(
    source_url: AbsoluteFsPath,
    code: String,
    loader: Option<Rc<SourceFileLoader>>,
) -> GetSourceFileFn {
    let Some(loader) = loader else {
        return Rc::new(|| None);
    };

    let cached: RefCell<Option<Option<Arc<SourceFile>>>> = RefCell::new(None);
    Rc::new(move || {
        let mut slot = cached.borrow_mut();
        if let Some(existing) = slot.as_ref() {
            return existing.clone();
        }
        let loaded = loader.load_source_file_with_contents(&source_url, code.clone());
        *slot = Some(loaded.clone());
        loaded
    })
}
