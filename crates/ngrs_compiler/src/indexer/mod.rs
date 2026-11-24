//! Angular template indexer (`@angular/compiler/src/indexer/`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/indexer/`

pub mod api;
pub mod context;
pub mod template;
pub mod transform;

pub use api::{
    AbsoluteSourceSpan, AbstractBoundTemplate, AttributeIdentifier, BoundAttributeIdentifier,
    BoundBindingConsumer, BoundReferenceTarget, BoundTargetAdapter, DirectiveHostIdentifier,
    DirectiveReference, ElementIdentifier, ElementOrTemplateIdentifier,
    ExpressionTargetIdentifier, IdentifierKind, IndexedComponent, IndexedComponentTemplate,
    IndexerError, LetDeclarationIdentifier, MethodIdentifier, NodeAdapter, PipeIdentifier,
    PropertyIdentifier, ReferenceIdentifier, ReferenceIdentifierTarget, TargetNode,
    TemplateIdentifier, TemplateNodeIdentifier, TopLevelIdentifier, UsedDirective,
    VariableIdentifier,
};
pub use context::{ComponentInfo, IndexerComponentInfo, IndexingContext, TemplateMeta};
pub use template::{
    IndexerVisitor, TemplateIdentifiersResult, get_indexer_template_identifiers,
    get_template_identifiers,
};
pub use transform::{generate_analysis, generate_indexer_analysis};

#[cfg(test)]
mod tests {
    use indexmap::{IndexMap, IndexSet};
    use pretty_assertions::assert_eq;

    use crate::directive_matching::{CssSelector, SelectorMatcher};
    use crate::property_mapping::ClassPropertyMapping;
    use crate::render3::view::t2_api::{MatchSource, SimpleDirectiveMeta, Target, TargetBinder};
    use crate::render3::view::t2_binder::R3TargetBinder;
    use crate::render3::view::template::{ParseTemplateOptions, parse_template};
    use crate::util::ParseSourceFile;

    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct MockDecl {
        name: String,
        file: String,
    }

    impl MockDecl {
        fn new(name: &str) -> Self {
            Self {
                name: name.to_owned(),
                file: "/TEST_FILE.ts".to_owned(),
            }
        }

        fn in_file(name: &str, file: &str) -> Self {
            Self {
                name: name.to_owned(),
                file: file.to_owned(),
            }
        }
    }

    struct MockNodeAdapter;

    impl NodeAdapter<MockDecl> for MockNodeAdapter {
        fn get_name(&self, node: &MockDecl) -> String {
            node.name.clone()
        }

        fn get_file_name(&self, node: &MockDecl) -> String {
            node.file.clone()
        }
    }

    struct DirSpec<'a> {
        selector: &'a str,
        decl: MockDecl,
        inputs: &'a [(&'a str, &'a str)],
        outputs: &'a [(&'a str, &'a str)],
        export_as: Option<Vec<&'a str>>,
    }

    fn bind_template(
        template: &str,
        preserve_whitespaces: bool,
        dirs: &[DirSpec<'_>],
        pipes: &[(&str, MockDecl)],
    ) -> Box<dyn AbstractBoundTemplate<MockDecl>> {
        let mut opts = ParseTemplateOptions {
            preserve_whitespaces: Some(preserve_whitespaces),
            ..ParseTemplateOptions::default()
        };
        if preserve_whitespaces {
            opts.leading_trivia_chars = Some(Vec::new());
        }
        let parsed = parse_template(template, "/TEST_FILE.ts", opts);

        let mut decl_by_key: IndexMap<String, MockDecl> = IndexMap::new();
        let mut matcher = SelectorMatcher::new();

        for (idx, d) in dirs.iter().enumerate() {
            let key = format!("dir#{idx}#{}", d.decl.name);
            decl_by_key.insert(key.clone(), d.decl.clone());
            let inputs_map: IndexMap<String, String> = d
                .inputs
                .iter()
                .map(|&(k, v)| (k.to_owned(), v.to_owned()))
                .collect();
            let outputs_map: IndexMap<String, String> = d
                .outputs
                .iter()
                .map(|&(k, v)| (k.to_owned(), v.to_owned()))
                .collect();
            let meta = SimpleDirectiveMeta {
                name: d.decl.name.clone(),
                ref_key: key,
                selector: Some(d.selector.to_owned()),
                is_component: true,
                inputs: ClassPropertyMapping::from_mapped_object(inputs_map),
                outputs: ClassPropertyMapping::from_mapped_object(outputs_map),
                export_as: d
                    .export_as
                    .as_ref()
                    .map(|v| v.iter().map(|s| (*s).to_owned()).collect()),
                is_structural: false,
                ng_content_selectors: None,
                preserve_whitespaces: false,
                animation_trigger_names: None,
                match_source: MatchSource::Selector,
            };
            let selectors = CssSelector::parse(d.selector).expect("valid selector");
            matcher.add_selectables(&selectors, vec![meta]);
        }

        let pipe_map: IndexMap<String, MockDecl> = pipes
            .iter()
            .map(|(name, decl)| ((*name).to_owned(), decl.clone()))
            .collect();

        let binder = R3TargetBinder::new(Some(&matcher), None);
        let bound = binder.bind(Target::from_template(parsed.nodes));

        Box::new(BoundTargetAdapter::new(
            bound,
            move |dir: &SimpleDirectiveMeta| {
                decl_by_key
                    .get(&dir.ref_key)
                    .cloned()
                    .unwrap_or_else(|| MockDecl::new(&dir.name))
            },
            move |pipe_name: &str| pipe_map.get(pipe_name).cloned(),
        ))
    }

    fn bind_simple(template: &str) -> Box<dyn AbstractBoundTemplate<MockDecl>> {
        bind_template(template, true, &[], &[])
    }

    #[test]
    fn handles_svg_comments_whitespace_empty_and_entity_interpolations() {
        // `<svg></svg>` -> strips `:svg:` prefix
        let svg_ids = get_template_identifiers(&*bind_simple("<svg></svg>")).identifiers;
        assert_eq!(svg_ids.len(), 1);
        assert_eq!(
            svg_ids[0],
            TopLevelIdentifier::Element(ElementIdentifier::new(
                "svg",
                AbsoluteSourceSpan::new(1, 4),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );

        // `<svg *ngIf="true"></svg>` -> outer Template comes first with name `svg`
        let svg_tpl_ids =
            get_template_identifiers(&*bind_simple("<svg *ngIf=\"true\"></svg>")).identifiers;
        assert_eq!(
            svg_tpl_ids[0],
            TopLevelIdentifier::Template(TemplateNodeIdentifier::new(
                "svg",
                AbsoluteSourceSpan::new(1, 4),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );

        // Comments in interpolations and leading whitespace
        let comment_interp =
            get_template_identifiers(&*bind_simple("{{   foo // comment   }}")).identifiers;
        assert_eq!(comment_interp.len(), 1);
        assert_eq!(
            comment_interp[0],
            TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(5, 8),
                None,
            ))
        );

        // Empty & HTML comment templates
        assert!(
            get_template_identifiers(&*bind_simple(""))
                .identifiers
                .is_empty()
        );
        assert!(
            get_template_identifiers(&*bind_simple("<!-- {{comment}} -->"))
                .identifiers
                .is_empty()
        );

        // Attribute interpolation preceded by `&nbsp;` HTML entity
        let entity_res = get_template_identifiers(&*bind_simple("<img src=\"&nbsp;{{foo}}\" />"));
        assert!(entity_res.errors.is_empty());
        assert_eq!(
            entity_res.identifiers.into_iter().collect::<Vec<_>>(),
            vec![
                TopLevelIdentifier::Element(ElementIdentifier::new(
                    "img",
                    AbsoluteSourceSpan::new(1, 4),
                    IndexSet::new(),
                    IndexSet::new(),
                )),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foo",
                    AbsoluteSourceSpan::new(18, 21),
                    None,
                )),
            ]
        );
    }

    #[test]
    fn extracts_property_reads_writes_method_calls_safe_reads_and_event() {
        // Implicit, `this.foo`, `this?.bar`, chained reads (`foo.bar.baz` -> only `foo`), collisions
        let res = get_template_identifiers(&*bind_simple(
            "{{this.foo}}{{this?.safeProp}}{{foo.bar.baz}}<div [bar]=\"bar ? bar : bar\" [emptyAttr] (click)=\"lhs=rhs($event)\"></div>",
        ));
        assert!(res.errors.is_empty(), "errors: {:?}", res.errors);
        let ids = &res.identifiers;

        assert!(ids.contains(&TopLevelIdentifier::Property(PropertyIdentifier::new(
            "foo",
            AbsoluteSourceSpan::new(7, 10),
            None,
        ))));
        assert!(ids.contains(&TopLevelIdentifier::Property(PropertyIdentifier::new(
            "safeProp",
            AbsoluteSourceSpan::new(20, 28),
            None,
        ))));
        assert!(ids.contains(&TopLevelIdentifier::Property(PropertyIdentifier::new(
            "foo",
            AbsoluteSourceSpan::new(32, 35),
            None,
        ))));
        // Non-implicit `.bar` and `.baz` are NOT indexed
        assert!(!ids.iter().any(|id| id.name() == "baz"));

        // Three distinct spans for `bar` in `bar ? bar : bar`
        let bar_spans: Vec<AbsoluteSourceSpan> = ids
            .iter()
            .filter(|id| id.kind() == IdentifierKind::Property && id.name() == "bar")
            .map(TopLevelIdentifier::span)
            .collect();
        assert_eq!(bar_spans.len(), 3);

        // Property write `lhs=rhs($event)` -> `lhs`, `rhs` (method call), and `$event`
        assert!(ids.iter().any(|id| id.name() == "lhs" && id.kind() == IdentifierKind::Property));
        assert!(ids.iter().any(|id| id.name() == "rhs" && id.kind() == IdentifierKind::Property));
        assert!(
            ids.iter()
                .any(|id| id.name() == "$event" && id.kind() == IdentifierKind::Property)
        );
    }

    #[test]
    fn extracts_references_variables_control_flow_and_let_declarations() {
        // Forward reference `{{foo}}<div #foo></div>`
        let fwd_ids = get_template_identifiers(&*bind_simple("{{foo}}<div #foo></div>")).identifiers;
        let expected_el = ElementIdentifier::new(
            "div",
            AbsoluteSourceSpan::new(8, 11),
            IndexSet::new(),
            IndexSet::new(),
        );
        let expected_ref = ReferenceIdentifier::new(
            "foo",
            AbsoluteSourceSpan::new(13, 16),
            Some(ReferenceIdentifierTarget::new(
                ElementOrTemplateIdentifier::Element(expected_el.clone()),
                None,
            )),
        );
        assert!(fwd_ids.contains(&TopLevelIdentifier::Element(expected_el)));
        assert!(fwd_ids.contains(&TopLevelIdentifier::Reference(expected_ref.clone())));
        assert!(fwd_ids.contains(&TopLevelIdentifier::Property(PropertyIdentifier::new(
            "foo",
            AbsoluteSourceSpan::new(2, 5),
            Some(ExpressionTargetIdentifier::Reference(expected_ref)),
        ))));

        // Directive reference `<div #foo="dirB" b-selector>`
        let decl_b = MockDecl::new("B");
        let dir_ref_ids = get_template_identifiers(&*bind_template(
            "<div #foo=\"dirB\" b-selector></div>",
            true,
            &[DirSpec {
                selector: "[b-selector]",
                decl: decl_b.clone(),
                inputs: &[],
                outputs: &[],
                export_as: Some(vec!["dirB"]),
            }],
            &[],
        ))
        .identifiers;
        let foo_ref = dir_ref_ids
            .iter()
            .find_map(TopLevelIdentifier::as_reference)
            .expect("#foo reference");
        assert_eq!(foo_ref.target.as_ref().unwrap().directive, Some(decl_b));

        // `*ngFor` variables, `@let` declarations, `@if (...; as alias)`, and `@for (...; let idx = $index)`
        let cf_tpl = "@let localVal = initExpr; @if (cond; as aliased) { @for (item of items; track item.id; let idx = $index) { {{ localVal + aliased + item + idx + $count }} } }";
        let cf_res = get_template_identifiers(&*bind_simple(cf_tpl));
        assert!(cf_res.errors.is_empty(), "unexpected errors: {:?}", cf_res.errors);
        let cf_ids = &cf_res.identifiers;

        let let_id = cf_ids
            .iter()
            .find_map(TopLevelIdentifier::as_let_declaration)
            .expect("@let localVal");
        assert_eq!(let_id.name, "localVal");
        assert_eq!(let_id.span, AbsoluteSourceSpan::new(5, 13));

        // Usage of `localVal` targets `LetDeclarationIdentifier`
        assert!(cf_ids.iter().any(|id| {
            id.as_property().is_some_and(|p| {
                p.name == "localVal"
                    && p.target
                        == Some(ExpressionTargetIdentifier::LetDeclaration(let_id.clone()))
            })
        }));

        // `@if` alias `aliased` and `@for` variables `item` & `idx` are recorded as `Variable`
        let var_names: Vec<&str> = cf_ids
            .iter()
            .filter_map(TopLevelIdentifier::as_variable)
            .map(|v| v.name.as_str())
            .collect();
        assert_eq!(var_names, vec!["aliased", "item", "idx"]);

        // Component-class expressions `initExpr`, `cond`, `items` have `target: None`
        for cls_prop in ["initExpr", "cond", "items"] {
            assert!(cf_ids.iter().any(|id| {
                id.as_property()
                    .is_some_and(|p| p.name == cls_prop && p.target.is_none())
            }));
        }

        // Implicit `$count` read resolves to synthetic `@for` variable (not component class `None`)
        assert!(cf_ids.iter().any(|id| {
            id.as_property()
                .is_some_and(|p| p.name == "$count" && p.target.is_some())
        }));
    }

    #[test]
    fn extracts_elements_templates_attributes_directives_inputs_outputs_and_pipes() {
        let comp_decl = MockDecl::new("MyComp");
        let pipe_decl = MockDecl::new("MyPipe");
        let tpl = "<my-comp staticAttr [myInput]=\"foo | myPipe | unknownPipe\" (myOutput)=\"onOut()\"></my-comp><ng-template attrA=\"1\"></ng-template>";
        let bound = bind_template(
            tpl,
            false,
            &[DirSpec {
                selector: "my-comp",
                decl: comp_decl.clone(),
                inputs: &[("myInput", "myInput"), ("staticAttr", "staticAttr")],
                outputs: &[("myOutput", "myOutput")],
                export_as: None,
            }],
            &[("myPipe", pipe_decl.clone())],
        );

        let res = get_template_identifiers(&*bound);
        assert!(res.errors.is_empty());
        let ids = &res.identifiers;

        // ElementIdentifier with `staticAttr` attribute and `MyComp` used directive
        let my_comp_el = ids
            .iter()
            .find_map(TopLevelIdentifier::as_element)
            .expect("my-comp element");
        assert_eq!(my_comp_el.name, "my-comp");
        assert_eq!(my_comp_el.span, AbsoluteSourceSpan::new(1, 8));
        assert!(my_comp_el.attributes.contains(&AttributeIdentifier::new(
            "staticAttr",
            AbsoluteSourceSpan::new(9, 19),
        )));
        assert!(my_comp_el.used_directives.contains(&DirectiveReference::new(
            comp_decl.clone(),
            Some("my-comp".to_owned()),
        )));

        // TemplateNodeIdentifier with `attrA="1"`
        let ng_tpl = ids
            .iter()
            .find_map(TopLevelIdentifier::as_template)
            .expect("ng-template");
        assert_eq!(ng_tpl.name, "ng-template");
        assert_eq!(ng_tpl.attributes.len(), 1);

        // Input (`[myInput]` + `staticAttr`) and Output (`(myOutput)`)
        assert!(ids.contains(&TopLevelIdentifier::BoundAttribute(
            BoundAttributeIdentifier::new(
                "staticAttr",
                AbsoluteSourceSpan::new(9, 19),
                IdentifierKind::Input,
                Some(TargetNode::new(comp_decl.clone())),
            )
        )));
        assert!(ids.contains(&TopLevelIdentifier::BoundAttribute(
            BoundAttributeIdentifier::new(
                "myInput",
                AbsoluteSourceSpan::new(21, 28),
                IdentifierKind::Input,
                Some(TargetNode::new(comp_decl.clone())),
            )
        )));
        assert!(ids.contains(&TopLevelIdentifier::BoundAttribute(
            BoundAttributeIdentifier::new(
                "myOutput",
                AbsoluteSourceSpan::new(60, 68),
                IdentifierKind::Output,
                Some(TargetNode::new(comp_decl)),
            )
        )));

        // Pipes (`myPipe` resolved, `unknownPipe` unresolved -> `target: None`)
        assert!(ids.contains(&TopLevelIdentifier::Pipe(PipeIdentifier::new(
            "myPipe",
            AbsoluteSourceSpan::new(37, 43),
            Some(TargetNode::new(pipe_decl)),
        ))));
        assert!(ids.contains(&TopLevelIdentifier::Pipe(PipeIdentifier::new(
            "unknownPipe",
            AbsoluteSourceSpan::new(46, 57),
            None,
        ))));
    }

    #[test]
    fn context_and_generate_analysis_handle_inline_and_external_templates() {
        let mut context = IndexingContext::<MockDecl>::new();
        let inline_decl = MockDecl::in_file("InlineCmp", "/src/inline.cmp.ts");
        let ext_decl = MockDecl::in_file("ExternalCmp", "/src/external.cmp.ts");

        context.add_component(IndexerComponentInfo::new(
            inline_decl.clone(),
            Some("inline-cmp".to_owned()),
            bind_simple("<div>{{foo}}</div>"),
            TemplateMeta::new(
                true,
                ParseSourceFile::new("<div>{{foo}}</div>", "/virtual/ignored.html"),
            ),
        ));
        context.add_component(IndexerComponentInfo::new(
            ext_decl.clone(),
            Some("ext-cmp".to_owned()),
            bind_simple("<span>{{bar}}</span>"),
            TemplateMeta::new(
                false,
                ParseSourceFile::new("<span>{{bar}}</span>", "/src/external.cmp.html"),
            ),
        ));

        assert_eq!(context.len(), 2);
        let analysis = generate_analysis(&context, MockNodeAdapter);
        assert_eq!(analysis.len(), 2);

        let inline_indexed = analysis.get(&inline_decl).expect("InlineCmp");
        assert_eq!(inline_indexed.name, "InlineCmp");
        assert_eq!(inline_indexed.selector.as_deref(), Some("inline-cmp"));
        assert_eq!(inline_indexed.file_url, "/src/inline.cmp.ts");
        // Inline templates inherit the component class's `file_url`!
        assert_eq!(inline_indexed.template.file_url, "/src/inline.cmp.ts");
        assert!(inline_indexed.errors.is_empty());

        let ext_indexed = analysis.get(&ext_decl).expect("ExternalCmp");
        assert_eq!(ext_indexed.name, "ExternalCmp");
        assert_eq!(ext_indexed.file_url, "/src/external.cmp.ts");
        // External templates retain `template_meta.file.url`!
        assert_eq!(ext_indexed.template.file_url, "/src/external.cmp.html");
        assert_eq!(
            ext_indexed.template.identifiers,
            get_template_identifiers(&*bind_simple("<span>{{bar}}</span>")).identifiers
        );
    }
}
