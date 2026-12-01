//! Port of `@angular/compiler/src/template/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/`

pub mod pipeline;

#[cfg(test)]
mod tests {
    use indexmap::IndexMap;

    use crate::constant_pool::ConstantPool;
    use crate::expression_parser::lexer::Lexer;
    use crate::expression_parser::parser::Parser;
    use crate::ml_parser::html_parser::HtmlParser;
    use crate::ml_parser::html_whitespaces::remove_whitespaces;
    use crate::ml_parser::lexer::TokenizeOptions;
    use crate::output::js_emitter::JsEmitter;
    use crate::output::output_ast as o;
    use crate::render3::r3_ast as t;
    use crate::render3::r3_template_transform::{Render3ParseOptions, html_ast_to_render3_ast};
    use crate::render3::view::api::{R3ComponentDeferMetadata, R3ForeignComponentMetadata};
    use crate::schema::DomElementSchemaRegistry;
    use crate::template_parser::binding_parser::BindingParser;
    use crate::util::r3_jit_type_source_span;

    use super::pipeline::ir;
    use super::pipeline::src::instruction;
    use super::pipeline::src::util::{create_op_xref_map, is_aria_attribute};
    use super::pipeline::{
        CompilationJob, CompilationJobKind, ComponentCompilationJob, ContextVariableValue,
        HostBindingInput, TemplateCompilationMode, ingest_component, ingest_host_binding,
    };

    fn parse_template_nodes(template_str: &str) -> Vec<t::Node> {
        let html_parser = HtmlParser::new();
        let tokenize_opts = TokenizeOptions::default();
        let html_res = html_parser.parse(template_str, "test.html", &tokenize_opts);
        assert!(
            html_res.errors.is_empty(),
            "HTML parse errors: {:?}",
            html_res.errors
        );
        let html_res = remove_whitespaces(html_res, true);

        let expr_parser = Parser::new(Lexer::new());
        let schema = DomElementSchemaRegistry::new();
        let mut binding_parser = BindingParser::new(&expr_parser, &schema, Vec::new());
        let r3_res = html_ast_to_render3_ast(
            &html_res.root_nodes,
            &mut binding_parser,
            Render3ParseOptions::default(),
        );
        assert!(
            r3_res.errors.is_empty(),
            "R3 transform errors: {:?}",
            r3_res.errors
        );
        r3_res.nodes
    }

    fn ingest_template_str<'a>(
        template_str: &str,
        pool: &'a mut ConstantPool,
    ) -> ComponentCompilationJob<'a> {
        let nodes = parse_template_nodes(template_str);
        ingest_component(
            "TestCmp",
            &nodes,
            pool,
            TemplateCompilationMode::Full,
            "test.ts",
            false,
            R3ComponentDeferMetadata::PerComponent {
                dependencies_fn: None,
            },
            None,
            Some("test.html".to_string()),
            false,
            false,
            None,
        )
    }

    #[test]
    fn ingests_elements_bindings_listeners_two_way_and_interpolations() {
        let mut pool = ConstantPool::default();
        let job = ingest_template_str(
            r#"<div id="main" [title]="pageTitle" [style.width.px]="w" [(value)]="val" (click)="onClick($event)" #box>Hello {{ name | uppercase }}!</div>"#,
            &mut pool,
        );

        assert_eq!(job.kind(), CompilationJobKind::Tmpl);
        assert_eq!(job.views.len(), 1);

        let root = job.root();
        let create_ops: Vec<&ir::CreateOp> = root.create.iter().collect();
        // ElementStart, TwoWayListener, Listener, Text(""), ElementEnd
        // (unused `I18nAttributesOp` is skipped directly during ingestion when no i18n bindings exist)
        assert_eq!(create_ops.len(), 5);

        let start_xref = match create_ops[0] {
            ir::CreateOp::ElementStart(el) => {
                assert_eq!(el.tag.as_deref(), Some("div"));
                assert_eq!(el.namespace, ir::Namespace::HTML);
                assert_eq!(
                    el.local_refs.as_refs(),
                    Some(&[ir::LocalRef::new("box", "")][..])
                );
                el.xref
            }
            other => panic!("expected ElementStart, got {other:?}"),
        };

        assert!(matches!(create_ops[1], ir::CreateOp::TwoWayListener(tw) if tw.name == "valueChange"));
        assert!(matches!(create_ops[2], ir::CreateOp::Listener(l) if l.name == "click" && !l.host_listener));
        let text_xref = match create_ops[3] {
            ir::CreateOp::Text(t) => {
                assert_eq!(t.initial_value, "");
                t.xref
            }
            other => panic!("expected Text, got {other:?}"),
        };
        assert!(matches!(create_ops[4], ir::CreateOp::ElementEnd(end) if end.xref == start_xref));

        let update_ops: Vec<&ir::UpdateOp> = root.update.iter().collect();
        // id="main", [title]="pageTitle", [style.width.px]="w", [(value)]="val", InterpolateText
        assert_eq!(update_ops.len(), 5);

        match update_ops[0] {
            ir::UpdateOp::Binding(b) => {
                assert_eq!(b.name, "id");
                assert_eq!(b.binding_kind, ir::BindingKind::Attribute);
                assert!(b.is_text_attribute);
            }
            other => panic!("expected static attr BindingOp, got {other:?}"),
        }
        match update_ops[1] {
            ir::UpdateOp::Binding(b) => {
                assert_eq!(b.name, "title");
                assert_eq!(b.binding_kind, ir::BindingKind::Property);
                assert!(!b.is_text_attribute);
                let expr = b.expression.as_expression().unwrap();
                assert!(matches!(
                    ir::as_ir_expression(expr),
                    Some(ir::IrExpression::LexicalRead(lex)) if lex.name == "pageTitle"
                ));
            }
            other => panic!("expected property BindingOp, got {other:?}"),
        }
        match update_ops[2] {
            ir::UpdateOp::Binding(b) => {
                assert_eq!(b.name, "width");
                assert_eq!(b.binding_kind, ir::BindingKind::StyleProperty);
                assert_eq!(b.unit.as_deref(), Some("px"));
            }
            other => panic!("expected style BindingOp, got {other:?}"),
        }
        match update_ops[3] {
            ir::UpdateOp::Binding(b) => {
                assert_eq!(b.name, "value");
                assert_eq!(b.binding_kind, ir::BindingKind::TwoWayProperty);
            }
            other => panic!("expected two-way BindingOp, got {other:?}"),
        }
        match update_ops[4] {
            ir::UpdateOp::InterpolateText(interp) => {
                assert_eq!(interp.target, text_xref);
                assert_eq!(interp.interpolation.strings, vec!["Hello ", "!"]);
                assert_eq!(interp.interpolation.expressions.len(), 1);
                assert!(matches!(
                    ir::as_ir_expression(&interp.interpolation.expressions[0]),
                    Some(ir::IrExpression::PipeBinding(pipe)) if pipe.name == "uppercase" && pipe.args.len() == 1
                ));
            }
            other => panic!("expected InterpolateTextOp, got {other:?}"),
        }

        let xref_map = create_op_xref_map(root);
        assert!(xref_map.contains_key(&start_xref));
        assert!(xref_map.contains_key(&text_xref));
    }

    #[test]
    fn ingests_if_else_if_else_with_alias() {
        let mut pool = ConstantPool::default();
        let job = ingest_template_str(
            r#"@if (user(); as u) { <span class="active">{{ u.name }}</span> } @else if (guest) { <p>Guest</p> } @else { <em>None</em> }"#,
            &mut pool,
        );

        // Root view + 3 branch views
        assert_eq!(job.views.len(), 4);
        let root = job.root();

        let create_ops: Vec<&ir::CreateOp> = root.create.iter().collect();
        assert_eq!(create_ops.len(), 3);
        let first_branch_xref = match create_ops[0] {
            ir::CreateOp::ConditionalCreate(op) => {
                assert_eq!(op.tag.as_deref(), Some("span"));
                assert_eq!(op.function_name_suffix, "Conditional");
                op.xref
            }
            other => panic!("expected ConditionalCreateOp, got {other:?}"),
        };
        assert!(matches!(
            create_ops[1],
            ir::CreateOp::ConditionalBranchCreate(op) if op.tag.as_deref() == Some("p")
        ));
        assert!(matches!(
            create_ops[2],
            ir::CreateOp::ConditionalBranchCreate(op) if op.tag.as_deref() == Some("em")
        ));

        let first_branch = job.view(first_branch_xref).unwrap();
        assert_eq!(
            first_branch.context_variables.get("u"),
            Some(&ContextVariableValue::Property(ir::CTX_REF.to_string()))
        );

        let cond_op = root
            .update
            .iter()
            .find_map(|op| match op {
                ir::UpdateOp::Conditional(c) => Some(c),
                _ => None,
            })
            .expect("expected ConditionalOp in root update");
        assert_eq!(cond_op.target, first_branch_xref);
        assert!(cond_op.test.is_none());
        assert_eq!(cond_op.conditions.len(), 3);
        assert!(cond_op.conditions[0].expr.is_some());
        assert_eq!(
            cond_op.conditions[0].alias.as_ref().map(|a| a.name.as_str()),
            Some("u")
        );
        assert!(cond_op.conditions[1].expr.is_some());
        assert!(cond_op.conditions[2].expr.is_none());
    }

    #[test]
    fn ingests_for_loop_with_empty_and_computed_variables() {
        let mut pool = ConstantPool::default();
        let job = ingest_template_str(
            r"@for (item of items; track item.id; let idx = $index, ev = $even) { <li>{{ idx }}: {{ item.label }}</li> } @empty { <p>No items</p> }",
            &mut pool,
        );

        // Root view + repeater view + empty view
        assert_eq!(job.views.len(), 3);
        let root = job.root();

        let rep_create = root
            .create
            .iter()
            .find_map(|op| match op {
                ir::CreateOp::RepeaterCreate(r) => Some(r),
                _ => None,
            })
            .expect("expected RepeaterCreateOp");
        assert_eq!(rep_create.num_slots_used, 3);
        assert_eq!(rep_create.tag.as_deref(), Some("li"));
        assert_eq!(rep_create.empty_tag.as_deref(), Some("p"));
        assert_eq!(rep_create.var_names.dollar_implicit, "item");
        assert!(rep_create.var_names.dollar_index.contains("idx"));
        assert!(rep_create.empty_view.is_some());

        let rep_view = job.view(rep_create.xref).unwrap();
        assert_eq!(
            rep_view.context_variables.get("item"),
            Some(&ContextVariableValue::Property("$implicit".to_string()))
        );
        assert!(rep_view.aliases.iter().any(|a| a.identifier == "ev"));

        let rep_update = root
            .update
            .iter()
            .find_map(|op| match op {
                ir::UpdateOp::Repeater(r) => Some(r),
                _ => None,
            })
            .expect("expected RepeaterOp");
        assert_eq!(rep_update.target, rep_create.xref);
        assert!(rep_update.target_slot.ptr_eq(&rep_create.handle));
    }

    #[test]
    fn ingests_switch_block_with_fallthrough_and_default() {
        let mut pool = ConstantPool::default();
        let job = ingest_template_str(
            r"@switch (mode) { @case ('a') @case ('b') { <span>AB</span> } @default { <span>Other</span> } }",
            &mut pool,
        );

        // Root view + 2 case group views
        assert_eq!(job.views.len(), 3);
        let root = job.root();

        let create_ops: Vec<&ir::CreateOp> = root.create.iter().collect();
        assert_eq!(create_ops.len(), 2);
        assert!(matches!(
            create_ops[0],
            ir::CreateOp::ConditionalCreate(op) if op.function_name_suffix == "Case"
        ));
        assert!(matches!(
            create_ops[1],
            ir::CreateOp::ConditionalBranchCreate(op) if op.function_name_suffix == "Case"
        ));

        let cond_op = root
            .update
            .iter()
            .find_map(|op| match op {
                ir::UpdateOp::Conditional(c) => Some(c),
                _ => None,
            })
            .expect("expected ConditionalOp for @switch");
        assert!(cond_op.test.is_some());
        // 'a', 'b', and @default => 3 ConditionalCaseExprs
        assert_eq!(cond_op.conditions.len(), 3);
        assert!(cond_op.conditions[0].expr.is_some());
        assert!(cond_op.conditions[1].expr.is_some());
        assert!(cond_op.conditions[2].expr.is_none());
    }

    #[test]
    fn ingests_defer_block_with_secondary_blocks_and_triggers() {
        let mut pool = ConstantPool::default();
        let job = ingest_template_str(
            r"@defer (when isReady; prefetch on idle; hydrate on viewport) { <heavy-cmp/> } @placeholder (minimum 200ms) { <div>Placeholder</div> } @loading (after 100ms; minimum 500ms) { <div>Loading...</div> } @error { <div>Failed</div> }",
            &mut pool,
        );

        // Root + main + loading + placeholder + error = 5 views
        assert_eq!(job.views.len(), 5);
        let root = job.root();

        let defer_op = root
            .create
            .iter()
            .find_map(|op| match op {
                ir::CreateOp::Defer(d) => Some(d),
                _ => None,
            })
            .expect("expected DeferOp");
        assert_eq!(defer_op.num_slots_used, 2);
        assert!(defer_op.placeholder_slot.is_some());
        assert!(defer_op.loading_slot.is_some());
        assert!(defer_op.error_slot.is_some());
        assert_eq!(defer_op.placeholder_minimum_time, Some(200.0));
        assert_eq!(defer_op.loading_after_time, Some(100.0));
        assert_eq!(defer_op.loading_minimum_time, Some(500.0));
        assert_eq!(
            defer_op.flags,
            Some(ir::TDeferDetailsFlags::HasHydrateTriggers)
        );

        let defer_on_ops: Vec<&ir::DeferOnOp> = root
            .create
            .iter()
            .filter_map(|op| match op {
                ir::CreateOp::DeferOn(d) => Some(d),
                _ => None,
            })
            .collect();
        // hydrate on viewport + prefetch on idle = 2 DeferOnOps (concrete trigger is `when isReady`)
        assert_eq!(defer_on_ops.len(), 2);
        assert_eq!(defer_on_ops[0].modifier, ir::DeferOpModifierKind::Hydrate);
        assert_eq!(
            defer_on_ops[0].trigger.kind(),
            ir::DeferTriggerKind::Viewport
        );
        assert_eq!(defer_on_ops[1].modifier, ir::DeferOpModifierKind::Prefetch);
        assert_eq!(defer_on_ops[1].trigger.kind(), ir::DeferTriggerKind::Idle);

        let defer_when_ops: Vec<&ir::DeferWhenOp> = root
            .update
            .iter()
            .filter_map(|op| match op {
                ir::UpdateOp::DeferWhen(w) => Some(w),
                _ => None,
            })
            .collect();
        assert_eq!(defer_when_ops.len(), 1);
        assert_eq!(defer_when_ops[0].modifier, ir::DeferOpModifierKind::None);
    }

    #[test]
    fn ingests_let_declarations_and_ng_template_and_structural_directives() {
        let mut pool = ConstantPool::default();
        let job = ingest_template_str(
            r#"@let total = price * qty; <ng-template let-item let-idx="index" #tpl><p>{{ item }} {{ total }}</p></ng-template><div *ngIf="total > 0" [title]="heading">Visible</div>"#,
            &mut pool,
        );

        // Root + explicit <ng-template> + structural *ngIf = 3 views
        assert_eq!(job.views.len(), 3);
        let root = job.root();

        let declare_let = root
            .create
            .iter()
            .find_map(|op| match op {
                ir::CreateOp::DeclareLet(d) => Some(d),
                _ => None,
            })
            .expect("expected DeclareLetOp");
        assert_eq!(declare_let.declared_name, "total");

        let store_let = root
            .update
            .iter()
            .find_map(|op| match op {
                ir::UpdateOp::StoreLet(s) => Some(s),
                _ => None,
            })
            .expect("expected StoreLetOp");
        assert_eq!(store_let.target, declare_let.xref);
        assert_eq!(store_let.declared_name, "total");

        let templates: Vec<&ir::TemplateOp> = root
            .create
            .iter()
            .filter_map(|op| match op {
                ir::CreateOp::Template(t) => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(templates.len(), 2);

        // First: explicit <ng-template>
        assert_eq!(templates[0].template_kind, ir::TemplateKind::NgTemplate);
        assert_eq!(templates[0].tag.as_deref(), Some("ng-template"));
        assert_eq!(
            templates[0].local_refs.as_refs(),
            Some(&[ir::LocalRef::new("tpl", "")][..])
        );
        let ng_tpl_view = job.view(templates[0].xref).unwrap();
        assert_eq!(
            ng_tpl_view.context_variables.get("item"),
            Some(&ContextVariableValue::Property("$implicit".to_string()))
        );
        assert_eq!(
            ng_tpl_view.context_variables.get("idx"),
            Some(&ContextVariableValue::Property("index".to_string()))
        );

        // Second: structural *ngIf
        assert_eq!(templates[1].template_kind, ir::TemplateKind::Structural);
        assert_eq!(templates[1].tag.as_deref(), Some("div"));
        // `[title]="heading"` on `<div *ngIf>` produces an ExtractedAttributeOp on the template
        // in root.create (for directive matching) and a BindingOp inside the child view!
        assert!(root.create.iter().any(|op| matches!(
            op,
            ir::CreateOp::ExtractedAttribute(ext)
                if ext.target == templates[1].xref && ext.name == "title"
        )));
    }

    #[test]
    fn ingests_host_bindings_properties_attributes_and_events() {
        let expr_parser = Parser::new(Lexer::new());
        let schema = DomElementSchemaRegistry::new();
        let mut binding_parser = BindingParser::new(&expr_parser, &schema, Vec::new());
        let span = r3_jit_type_source_span("Directive", "MyDir", "my_dir.ts");

        let props = binding_parser.create_bound_host_properties(
            [
                ("title", "myTitle"),
                ("attr.aria-label", "'Close ' + label"),
                ("class.active", "isActive"),
            ],
            &span,
        );
        let events = binding_parser.create_directive_host_event_asts(
            [
                ("click", "handleClick($event)"),
                ("window:resize", "onResize()"),
            ],
            &span,
        );
        let mut attributes = IndexMap::new();
        attributes.insert(
            "role".to_string(),
            o::literal_with_type("button", None, Some(span.clone())),
        );

        let mut pool = ConstantPool::default();
        let job = ingest_host_binding(
            HostBindingInput {
                component_name: "MyDir".to_string(),
                component_selector: "[myDir]".to_string(),
                properties: props,
                attributes,
                events,
                legacy_optional_chaining: false,
                enable_css_var_namespacing: false,
            },
            &mut binding_parser,
            &mut pool,
        );

        assert!(binding_parser.errors.is_empty());
        assert_eq!(job.kind(), CompilationJobKind::Host);
        assert_eq!(job.mode(), TemplateCompilationMode::DomOnly);
        assert_eq!(job.root.create.len(), 2);
        assert_eq!(job.root.update.len(), 4);

        let listeners: Vec<&ir::ListenerOp> = job
            .root
            .create
            .iter()
            .filter_map(|op| match op {
                ir::CreateOp::Listener(l) => Some(l),
                _ => None,
            })
            .collect();
        assert_eq!(listeners.len(), 2);
        assert!(listeners[0].host_listener);
        assert_eq!(listeners[0].name, "click");
        assert_eq!(listeners[0].event_target, None);
        assert_eq!(listeners[1].name, "resize");
        assert_eq!(listeners[1].event_target.as_deref(), Some("window"));

        let bindings: Vec<&ir::BindingOp> = job
            .root
            .update
            .iter()
            .filter_map(|op| match op {
                ir::UpdateOp::Binding(b) => Some(b),
                _ => None,
            })
            .collect();
        assert_eq!(bindings.len(), 4);
        assert_eq!(bindings[0].name, "title");
        assert_eq!(bindings[0].binding_kind, ir::BindingKind::Property);
        assert_eq!(bindings[1].name, "aria-label");
        assert_eq!(bindings[1].binding_kind, ir::BindingKind::Attribute);
        assert_eq!(bindings[2].name, "class.active");
        assert_eq!(bindings[3].name, "role");
        assert!(bindings[3].is_text_attribute);
    }

    #[test]
    fn instruction_builders_op_list_and_ir_expression_transforms_work() {
        assert!(is_aria_attribute("aria-label"));
        assert!(!is_aria_attribute("aria-"));
        assert!(!is_aria_attribute("arial"));

        let span = r3_jit_type_source_span("Component", "App", "app.ts");
        let emitter = JsEmitter::new();

        let el_start = instruction::element_start(0, "div", Some(1), None, span.clone());
        let txt = instruction::text(1, "Hello", Some(span.clone()));
        let el_end = instruction::element_end(Some(span.clone()));

        let mut list = ir::OpList::<ir::CreateOp>::new();
        let id_start = list.push(el_start);
        let id_end = list.push(el_end);
        list.insert_before(id_end, txt);
        assert_eq!(list.len(), 3);
        assert_eq!(list.first_id(), Some(id_start));

        let stmts: Vec<o::Statement> = list
            .iter()
            .map(|op| match op {
                ir::CreateOp::Statement(s) => s.statement.clone(),
                other => panic!("expected StatementOp, got {other:?}"),
            })
            .collect();
        let js = emitter.emit_statements(&stmts);
        assert!(js.contains("ɵɵelementStart(0,'div',1)"), "got js:\n{js}");
        assert!(js.contains("ɵɵtext(1,'Hello')"), "got js:\n{js}");
        assert!(js.contains("ɵɵelementEnd()"), "got js:\n{js}");

        // Verify variadic textInterpolate instruction builder
        let interp_op = instruction::text_interpolate(
            &["A ".to_string(), "!".to_string()],
            &[o::variable("ctx").prop("name")],
            span.clone(),
        );
        if let ir::UpdateOp::Statement(s) = interp_op {
            let emitted = emitter.emit_statements(&[s.statement]);
            assert!(
                emitted.contains("ɵɵtextInterpolate1('A ',ctx.name,'!')"),
                "got emitted:\n{emitted}"
            );
        } else {
            panic!("expected StatementOp");
        }

        // Verify non-IR WrappedNodeExpr returns None from `as_ir_expression` and Debug works
        let non_ir = o::Expression::WrappedNode(o::WrappedNodeExpr::new("ts_type_node"));
        assert!(ir::as_ir_expression(&non_ir).is_none());
        let ir_wrapped = ir::LexicalReadExpr::new("foo").into_expr();
        assert!(format!("{ir_wrapped:?}").contains("LexicalRead"));

        // Verify ArrowFunction parameter lexical read resolution and ForeignComponent ingestion
        let mut pool = ConstantPool::default();
        let nodes = parse_template_nodes(
            r#"<ReactButton [onClick]="(ev) => ev.target + ctxVal">Click</ReactButton>"#,
        );
        let job = ingest_component(
            "App",
            &nodes,
            &mut pool,
            TemplateCompilationMode::Full,
            "app.ts",
            false,
            R3ComponentDeferMetadata::PerComponent {
                dependencies_fn: None,
            },
            None,
            None,
            false,
            false,
            Some(vec![R3ForeignComponentMetadata {
                name: "ReactButton".to_string(),
                component: o::variable("ReactButton"),
            }]),
        );
        assert_eq!(job.consts.len(), 1);
        let fc = job
            .root()
            .create
            .iter()
            .find_map(|op| match op {
                ir::CreateOp::ForeignComponent(fc) => Some(fc),
                _ => None,
            })
            .expect("expected ForeignComponentOp");
        let on_click = fc.props.get("onClick").expect("expected onClick prop");
        let o::Expression::ArrowFunction(arrow) = on_click else {
            panic!("expected ArrowFunctionExpr, got {on_click:?}");
        };
        let o::ArrowFunctionBody::Expr(body) = &arrow.body else {
            panic!("expected expression body");
        };
        let o::Expression::BinaryOperator(bin) = body.as_ref() else {
            panic!("expected BinaryOperatorExpr");
        };
        // `ev.target` uses `ReadVar("ev")` (resolved parameter), while `ctxVal` remains `LexicalReadExpr("ctxVal")`!
        if let o::Expression::ReadProp(prop) = bin.lhs.as_ref() {
            assert!(matches!(prop.receiver.as_ref(), o::Expression::ReadVar(rv) if rv.name == "ev"));
        } else {
            panic!("expected ReadProp for ev.target");
        }
        assert!(matches!(
            ir::as_ir_expression(&bin.rhs),
            Some(ir::IrExpression::LexicalRead(lex)) if lex.name == "ctxVal"
        ));
    }
}
