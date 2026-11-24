//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/indexer/test/context_spec.ts`.

use ngrs_compiler::indexer::{IndexerComponentInfo, IndexingContext, TemplateMeta};
use ngrs_compiler::render3::view::template::ParseTemplateOptions;
use ngrs_compiler::util::ParseSourceFile;
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::reflection::DeclarationNode;
use pretty_assertions::assert_eq;
use tsrs_ast::get_source_file_of_node;

use crate::util::{get_bound_template, get_component_declaration};

#[test]
fn component_analysis_context_should_store_and_return_information_about_components() {
    run_in_each_file_system(|_os| {
        let mut context = IndexingContext::<DeclarationNode>::new();
        let decl = get_component_declaration("class C {};", "C");
        let file_name = get_source_file_of_node(decl.node)
            .expect("source file")
            .file_name()
            .to_owned();
        let bound_template = get_bound_template(
            "<div></div>",
            ParseTemplateOptions::default(),
            &[],
            &[],
        );

        context.add_component(IndexerComponentInfo::new(
            decl.node,
            Some("c-selector".to_owned()),
            bound_template,
            TemplateMeta::new(false, ParseSourceFile::new("<div></div>", &file_name)),
        ));

        let expected_bound_template = get_bound_template(
            "<div></div>",
            ParseTemplateOptions::default(),
            &[],
            &[],
        );
        assert_eq!(context.components.len(), 1);
        let stored = &context.components[0];
        assert_eq!(stored.declaration, decl.node);
        assert_eq!(stored.selector.as_deref(), Some("c-selector"));
        assert_eq!(
            stored.bound_template.get_template_ast(),
            expected_bound_template.get_template_ast()
        );
        assert_eq!(
            stored.template_meta,
            TemplateMeta::new(false, ParseSourceFile::new("<div></div>", &file_name))
        );
    });
}
