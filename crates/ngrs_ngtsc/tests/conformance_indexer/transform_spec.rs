//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/indexer/test/transform_spec.ts`.

use ngrs_compiler::indexer::{
    AbstractBoundTemplate, IndexedComponent, IndexedComponentTemplate, IndexerComponentInfo,
    IndexingContext, NodeAdapter, TemplateMeta, generate_indexer_analysis,
    get_indexer_template_identifiers,
};
use ngrs_compiler::render3::view::template::ParseTemplateOptions;
use ngrs_compiler::util::ParseSourceFile;
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::reflection::{ClassDeclaration, DeclarationNode};
use pretty_assertions::assert_eq;
use tsrs_ast::{get_source_file_of_node, is_class_declaration};

use crate::util::{get_bound_template, get_component_declaration};

struct TestNodeAdapter;

impl NodeAdapter<DeclarationNode> for TestNodeAdapter {
    fn get_name(&self, node: &DeclarationNode) -> String {
        if is_class_declaration(*node)
            && let Some(name_node) = node.name()
        {
            return name_node.text().to_owned();
        }
        String::new()
    }

    fn get_file_name(&self, node: &DeclarationNode) -> String {
        get_source_file_of_node(*node)
            .map_or_else(String::new, |sf| sf.file_name().to_owned())
    }
}

fn populate_context(
    context: &mut IndexingContext<DeclarationNode>,
    component: &ClassDeclaration,
    selector: &str,
    template: &str,
    bound_template: Box<dyn AbstractBoundTemplate<DeclarationNode>>,
    is_inline: bool,
) {
    let sf_file_name = get_source_file_of_node(component.node)
        .expect("source file")
        .file_name()
        .to_owned();
    context.add_component(IndexerComponentInfo::new(
        component.node,
        Some(selector.to_owned()),
        bound_template,
        TemplateMeta::new(is_inline, ParseSourceFile::new(template, sf_file_name)),
    ));
}

#[test]
fn generate_indexer_analysis_should_emit_component_and_template_analysis_information() {
    run_in_each_file_system(|_os| {
        let mut context = IndexingContext::<DeclarationNode>::new();
        let decl = get_component_declaration("class C {}", "C");
        let sf_file_name = get_source_file_of_node(decl.node)
            .expect("source file")
            .file_name()
            .to_owned();
        let template = "<div>{{foo}}</div>";
        populate_context(
            &mut context,
            &decl,
            "c-selector",
            template,
            get_bound_template(template, ParseTemplateOptions::default(), &[], &[]),
            false,
        );
        let analysis = generate_indexer_analysis(&context, TestNodeAdapter);

        assert_eq!(analysis.len(), 1);

        let info = analysis.get(&decl.node);
        let expected_identifiers = get_indexer_template_identifiers(&*get_bound_template(
            "<div>{{foo}}</div>",
            ParseTemplateOptions::default(),
            &[],
            &[],
        ))
        .identifiers;
        assert_eq!(
            info,
            Some(&IndexedComponent {
                name: "C".to_owned(),
                selector: Some("c-selector".to_owned()),
                file_url: sf_file_name.clone(),
                template: IndexedComponentTemplate {
                    identifiers: expected_identifiers,
                    file_url: sf_file_name,
                },
                errors: Vec::new(),
            })
        );
    });
}

#[test]
fn generate_indexer_analysis_should_give_inline_templates_the_component_source_file() {
    run_in_each_file_system(|_os| {
        let mut context = IndexingContext::<DeclarationNode>::new();
        let decl = get_component_declaration("class C {}", "C");
        let sf_file_name = get_source_file_of_node(decl.node)
            .expect("source file")
            .file_name()
            .to_owned();
        let template = "<div>{{foo}}</div>";
        populate_context(
            &mut context,
            &decl,
            "c-selector",
            "<div>{{foo}}</div>",
            get_bound_template(template, ParseTemplateOptions::default(), &[], &[]),
            true,
        );
        let analysis = generate_indexer_analysis(&context, TestNodeAdapter);

        assert_eq!(analysis.len(), 1);

        let info = analysis.get(&decl.node).expect("info should be defined");
        assert_eq!(info.template.file_url, sf_file_name);
    });
}

#[test]
fn generate_indexer_analysis_should_give_external_templates_their_own_source_file() {
    run_in_each_file_system(|_os| {
        let mut context = IndexingContext::<DeclarationNode>::new();
        let decl = get_component_declaration("class C {}", "C");
        let sf_file_name = get_source_file_of_node(decl.node)
            .expect("source file")
            .file_name()
            .to_owned();
        let template = "<div>{{foo}}</div>";
        populate_context(
            &mut context,
            &decl,
            "c-selector",
            template,
            get_bound_template(template, ParseTemplateOptions::default(), &[], &[]),
            false,
        );
        let analysis = generate_indexer_analysis(&context, TestNodeAdapter);

        assert_eq!(analysis.len(), 1);

        let info = analysis.get(&decl.node).expect("info should be defined");
        assert_eq!(info.template.file_url, sf_file_name);
    });
}
