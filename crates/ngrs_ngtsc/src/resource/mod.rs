//! Port of `@angular/compiler-cli/src/ngtsc/resource/`
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/resource/`

pub mod loader;

pub use loader::{
    AdapterResourceLoader, ComponentResourceType, ResourceHost, ResourceHostContext,
    ResourceLoaderContext, TransformResourceResult, UnknownComponentResourceTypeError,
};

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::str::FromStr;

    use ngrs_compiler::resource_loader::ResourceLoader;
    use pretty_assertions::assert_eq;
    use rustc_hash::{FxHashMap, FxHashSet};
    use tsrs_core::CompilerOptions;

    use super::*;

    struct MockResourceHost {
        files: FxHashMap<String, String>,
        root_dirs: Vec<String>,
        modified: Option<FxHashSet<String>>,
        allow_preload: bool,
        transform_prefix: Option<String>,
        read_count: Cell<usize>,
    }

    impl MockResourceHost {
        fn new() -> Self {
            Self {
                files: FxHashMap::default(),
                root_dirs: vec!["/workspace/src".to_owned()],
                modified: None,
                allow_preload: true,
                transform_prefix: None,
                read_count: Cell::new(0),
            }
        }

        fn insert(&mut self, path: &str, content: &str) {
            self.files.insert(path.to_owned(), content.to_owned());
        }
    }

    impl ResourceHost for MockResourceHost {
        fn read_resource(&self, file_name: &str) -> Result<String, String> {
            self.read_count.set(self.read_count.get() + 1);
            self.files
                .get(file_name)
                .cloned()
                .ok_or_else(|| format!("ENOENT: {file_name}"))
        }

        fn transform_resource(
            &self,
            data: &str,
            context: &ResourceHostContext,
        ) -> Result<Option<TransformResourceResult>, String> {
            let Some(prefix) = &self.transform_prefix else {
                return Ok(None);
            };
            Ok(Some(TransformResourceResult::new(format!(
                "/* {}:{}:{:?} */ {prefix}{data}",
                context.class_name,
                context.resource_type,
                context.resource_file.as_deref().unwrap_or("<inline>")
            ))))
        }

        fn get_modified_resource_files(&self) -> Option<FxHashSet<String>> {
            self.modified.clone()
        }

        fn can_preload(&self) -> bool {
            self.allow_preload
        }

        fn can_transform_resource(&self) -> bool {
            self.transform_prefix.is_some()
        }

        fn file_exists(&self, file_name: &str) -> bool {
            self.files.contains_key(file_name)
        }

        fn root_dirs(&self) -> &[String] {
            &self.root_dirs
        }

        fn get_current_directory(&self) -> String {
            "/workspace".to_owned()
        }
    }

    #[test]
    fn component_resource_type_formatting_and_parsing() {
        assert_eq!(ComponentResourceType::Template.as_str(), "template");
        assert_eq!(ComponentResourceType::Style.as_str(), "style");
        assert_eq!(
            ComponentResourceType::from_str("template"),
            Ok(ComponentResourceType::Template)
        );
        assert_eq!(
            ComponentResourceType::from_str("style"),
            Ok(ComponentResourceType::Style)
        );
        assert!(ComponentResourceType::from_str("script").is_err());
    }

    #[test]
    fn resolves_relative_rooted_rootdirs_and_scss_fallback_paths() {
        let mut host = MockResourceHost::new();
        host.root_dirs = vec![
            "/workspace/src".to_owned(),
            "/workspace/bazel-out/gen".to_owned(),
        ];
        host.insert("/workspace/src/app/app.component.html", "<h1>App</h1>");
        host.insert("/workspace/src/shared/theme.css", ".theme {}");
        host.insert(
            "/workspace/bazel-out/gen/app/generated.component.css",
            ".gen {}",
        );

        let loader = AdapterResourceLoader::new(host, CompilerOptions::default());

        // Bare relative filename without `./`
        assert_eq!(
            loader
                .resolve("app.component.html", "/workspace/src/app/app.component.ts")
                .unwrap(),
            "/workspace/src/app/app.component.html"
        );

        // Rooted `/` URL resolved against `rootDirs` + `.scss` -> `.css` precompiled fallback
        assert_eq!(
            loader
                .resolve("/shared/theme.scss", "/workspace/src/app/app.component.ts")
                .unwrap(),
            "/workspace/src/shared/theme.css"
        );

        // Sibling `rootDirs` lookup + `.scss` -> `.css` fallback
        assert_eq!(
            loader
                .resolve(
                    "./generated.component.scss",
                    "/workspace/src/app/app.component.ts"
                )
                .unwrap(),
            "/workspace/bazel-out/gen/app/generated.component.css"
        );

        assert!(
            loader
                .resolve("./missing.html", "/workspace/src/app/app.component.ts")
                .is_err()
        );
    }

    #[test]
    fn preload_transform_cache_and_resource_loader_trait_integration() {
        let mut host = MockResourceHost::new();
        host.transform_prefix = Some("[compiled] ".to_owned());
        host.insert("/workspace/src/app/app.component.html", "<p>Hi</p>");
        host.insert("/workspace/src/app/app.component.scss", ".box { color: red; }");

        let mut modified = FxHashSet::default();
        modified.insert("/workspace/src/app/app.component.scss".to_owned());
        host.modified = Some(modified);

        let loader = AdapterResourceLoader::with_default_options(host);
        assert!(loader.can_preload());
        assert!(loader.can_preprocess());

        let style_ctx = ResourceLoaderContext::new(
            ComponentResourceType::Style,
            "/workspace/src/app/app.component.ts",
            "AppComponent",
        );
        let tpl_ctx = ResourceLoaderContext::new(
            ComponentResourceType::Template,
            "/workspace/src/app/app.component.ts",
            "AppComponent",
        );

        // Preload external style (triggers transform_resource)
        assert_eq!(
            loader
                .preload("/workspace/src/app/app.component.scss", &style_ctx)
                .unwrap(),
            true
        );
        // Second preload hits cache without reading again
        assert_eq!(
            loader
                .preload("/workspace/src/app/app.component.scss", &style_ctx)
                .unwrap(),
            false
        );
        assert_eq!(loader.host().read_count.get(), 1);

        // Access via `ngrs_compiler::resource_loader::ResourceLoader` trait
        let compiler_loader: &dyn ResourceLoader = &loader;
        let loaded_style = compiler_loader
            .get("/workspace/src/app/app.component.scss")
            .unwrap();
        assert!(loaded_style.contains("[compiled] .box { color: red; }"));
        assert_eq!(loader.host().read_count.get(), 1);

        // Template preload does NOT run style transform
        loader
            .preload("/workspace/src/app/app.component.html", &tpl_ctx)
            .unwrap();
        assert_eq!(
            compiler_loader
                .get("/workspace/src/app/app.component.html")
                .unwrap(),
            "<p>Hi</p>"
        );

        // Inline preprocessing transforms styles and leaves templates untouched
        let inline_style = loader
            .preprocess_inline(".inline { display: flex; }", &style_ctx.with_order(0))
            .unwrap();
        assert!(inline_style.contains("[compiled] .inline { display: flex; }"));
        assert_eq!(
            loader.preprocess_inline("<div>inline</div>", &tpl_ctx).unwrap(),
            "<div>inline</div>"
        );

        // Selective invalidation via `get_modified_resource_files`
        loader.invalidate_modified();
        assert!(!loader.is_cached("/workspace/src/app/app.component.scss"));
        assert!(loader.is_cached("/workspace/src/app/app.component.html"));

        // Full invalidation
        loader.invalidate();
        assert!(!loader.is_cached("/workspace/src/app/app.component.html"));
    }
}
