//! 1:1 Rust port of `@angular/language-service/src/attribute_completions.ts`.
//!
//! Builds the prioritized attribute/input/output/two-way/structural/DOM completion table for an
//! `Element` or `Template` node:
//! 1. Inputs, outputs, and two-way `[(prop)]` bindings of directives matched on the element (or
//!    matching the element's tag selector).
//! 2. Attribute-selector directives (`[routerLink]`, `[ngClass]`) and structural directives
//!    (`*ngIf`, `*ngFor`) available in scope or auto-importable from workspace / `node_modules`.
//! 3. Native HTML DOM attributes, properties (`[className]`, `[disabled]`), and events (`(click)`).

use indexmap::IndexMap;
use ngrs_compiler::directive_matching::CssSelector;
use serde_json::{Value, json};
use tsrs_ast::get_source_file_of_node;

use crate::core::NgCompiler;
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::GetPotentialAngularMetaOptions;

use super::quick_info::selector_matches_element_tag;
use super::session::DirectiveSymbol as ExtDirectiveSymbol;

#[derive(Debug, Clone)]
pub enum AttributeCompletionEntry {
    DirectiveInput {
        property_name: String,
        class_name: String,
        is_in_scope: bool,
        package_specifier: Option<String>,
        file_path: String,
        two_way_supported: bool,
        is_required: bool,
    },
    DirectiveOutput {
        event_name: String,
        class_name: String,
        is_in_scope: bool,
        package_specifier: Option<String>,
        file_path: String,
    },
    DirectiveAttribute {
        attribute: String,
        class_name: String,
        is_structural: bool,
        is_in_scope: bool,
        package_specifier: Option<String>,
        file_path: String,
    },
    DomAttribute {
        attribute: String,
        property: String,
    },
    DomProperty {
        property: String,
    },
    DomEvent {
        event_name: String,
    },
}

/// Builds the ordered attribute completion table for `tag_name` in `component`'s template.
pub fn build_attribute_completion_items(
    compiler: &mut NgCompiler,
    component: &ClassDeclaration,
    tag_name: &str,
    external_directives: &[ExtDirectiveSymbol],
) -> Vec<Value> {
    let mut table: IndexMap<String, AttributeCompletionEntry> = IndexMap::new();
    let comp_file = get_source_file_of_node(component.node)
        .map(|sf| sf.file_name().to_owned())
        .unwrap_or_default();

    let pot_dirs = compiler
        .get_template_type_checker()
        .get_potential_template_directives(
            component,
            GetPotentialAngularMetaOptions {
                include_external_module: true,
            },
        );
    let prog = compiler.get_current_program();

    // Priority 1 & 2A: Directives from `TemplateTypeChecker` (in-scope + workspace + loaded `.d.ts`)
    for pd in &pot_dirs {
        let matches_tag = selector_matches_element_tag(pd.selector.as_deref(), tag_name);
        let meta_opt = prog.get_source_file(&pd.r#ref.file_path).and_then(|sf| {
            super::utils::collect_classes_in_sf(sf)
                .into_iter()
                .find(|c| c.name == pd.r#ref.name)
                .and_then(|c| compiler.get_template_type_checker().get_directive_metadata(&c))
        });

        if matches_tag
            && let Some(meta) = &meta_opt
        {
            for prop_val in meta.inputs.iter() {
                let pub_input = &prop_val.binding_property_name;
                let two_way = meta
                    .outputs
                    .has_binding_property_name(&format!("{pub_input}Change"));
                let key = format!("input:{pub_input}");
                table.entry(key).or_insert_with(|| AttributeCompletionEntry::DirectiveInput {
                    property_name: pub_input.clone(),
                    class_name: pd.r#ref.name.clone(),
                    is_in_scope: pd.is_in_scope,
                    package_specifier: pd.r#ref.module_specifier.clone(),
                    file_path: pd.r#ref.file_path.clone(),
                    two_way_supported: two_way,
                    is_required: prop_val.required,
                });
            }
            for out_val in meta.outputs.iter() {
                let pub_output = &out_val.binding_property_name;
                let key = format!("output:{pub_output}");
                table
                    .entry(key)
                    .or_insert_with(|| AttributeCompletionEntry::DirectiveOutput {
                        event_name: pub_output.clone(),
                        class_name: pd.r#ref.name.clone(),
                        is_in_scope: pd.is_in_scope,
                        package_specifier: pd.r#ref.module_specifier.clone(),
                        file_path: pd.r#ref.file_path.clone(),
                    });
            }
        }

        // Attribute-selector directives (`[routerLink]`, `*ngIf`, etc.)
        if let Some(sel_str) = pd.selector.as_deref()
            && let Ok(selectors) = CssSelector::parse(sel_str)
        {
            for sel in selectors {
                if let Some(sel_el) = sel.element.as_deref()
                    && sel_el != tag_name
                {
                    continue;
                }
                for pair in sel.attrs.chunks(2) {
                    let Some(attr_name) = pair.first() else {
                        continue;
                    };
                    let val = pair.get(1).map(String::as_str).unwrap_or("");
                    if !val.is_empty() || attr_name.is_empty() {
                        continue;
                    }
                    let has_input = meta_opt
                        .as_ref()
                        .is_some_and(|m| m.inputs.has_binding_property_name(attr_name));

                    if pd.is_structural {
                        let key = format!("struct:{attr_name}");
                        table.entry(key).or_insert_with(|| {
                            AttributeCompletionEntry::DirectiveAttribute {
                                attribute: attr_name.clone(),
                                class_name: pd.r#ref.name.clone(),
                                is_structural: true,
                                is_in_scope: pd.is_in_scope,
                                package_specifier: pd.r#ref.module_specifier.clone(),
                                file_path: pd.r#ref.file_path.clone(),
                            }
                        });
                    } else if has_input {
                        let two_way = meta_opt.as_ref().is_some_and(|m| {
                            m.outputs
                                .has_binding_property_name(&format!("{attr_name}Change"))
                        });
                        let key = format!("input:{attr_name}");
                        table
                            .entry(key)
                            .or_insert_with(|| AttributeCompletionEntry::DirectiveInput {
                                property_name: attr_name.clone(),
                                class_name: pd.r#ref.name.clone(),
                                is_in_scope: pd.is_in_scope,
                                package_specifier: pd.r#ref.module_specifier.clone(),
                                file_path: pd.r#ref.file_path.clone(),
                                two_way_supported: two_way,
                                is_required: false,
                            });
                    } else {
                        let key = format!("attr:{attr_name}");
                        table.entry(key).or_insert_with(|| {
                            AttributeCompletionEntry::DirectiveAttribute {
                                attribute: attr_name.clone(),
                                class_name: pd.r#ref.name.clone(),
                                is_structural: false,
                                is_in_scope: pd.is_in_scope,
                                package_specifier: pd.r#ref.module_specifier.clone(),
                                file_path: pd.r#ref.file_path.clone(),
                            }
                        });
                    }
                }
            }
        }
    }

    // Priority 2B: Unimported `node_modules` / `tsconfig.paths` directives from universal index
    for ext in external_directives {
        if ext.is_pipe || ext.is_ng_module {
            continue;
        }
        if selector_matches_element_tag(Some(&ext.selector), tag_name) {
            for inp in &ext.inputs {
                let bname = inp.binding_name.as_deref().unwrap_or(&inp.name);
                let two_way = ext.outputs.iter().any(|o| {
                    o.binding_name.as_deref().unwrap_or(&o.name) == format!("{bname}Change")
                });
                let key = format!("input:{bname}");
                table
                    .entry(key)
                    .or_insert_with(|| AttributeCompletionEntry::DirectiveInput {
                        property_name: bname.to_owned(),
                        class_name: ext.class_name.clone(),
                        is_in_scope: false,
                        package_specifier: ext.package_specifier.clone(),
                        file_path: ext.file_path.clone(),
                        two_way_supported: two_way,
                        is_required: inp.is_required,
                    });
            }
            for out in &ext.outputs {
                let bname = out.binding_name.as_deref().unwrap_or(&out.name);
                let key = format!("output:{bname}");
                table
                    .entry(key)
                    .or_insert_with(|| AttributeCompletionEntry::DirectiveOutput {
                        event_name: bname.to_owned(),
                        class_name: ext.class_name.clone(),
                        is_in_scope: false,
                        package_specifier: ext.package_specifier.clone(),
                        file_path: ext.file_path.clone(),
                    });
            }
        }
        if let Ok(selectors) = CssSelector::parse(&ext.selector) {
            for sel in selectors {
                if let Some(sel_el) = sel.element.as_deref()
                    && sel_el != tag_name
                {
                    continue;
                }
                for pair in sel.attrs.chunks(2) {
                    if let Some(attr_name) = pair.first()
                        && pair.get(1).map(String::as_str).unwrap_or("").is_empty()
                        && !attr_name.is_empty()
                    {
                        let has_inp = ext
                            .inputs
                            .iter()
                            .any(|i| i.binding_name.as_deref().unwrap_or(&i.name) == attr_name);
                        if has_inp {
                            let key = format!("input:{attr_name}");
                            table.entry(key).or_insert_with(|| {
                                AttributeCompletionEntry::DirectiveInput {
                                    property_name: attr_name.clone(),
                                    class_name: ext.class_name.clone(),
                                    is_in_scope: false,
                                    package_specifier: ext.package_specifier.clone(),
                                    file_path: ext.file_path.clone(),
                                    two_way_supported: false,
                                    is_required: false,
                                }
                            });
                        } else {
                            let key = format!("attr:{attr_name}");
                            table.entry(key).or_insert_with(|| {
                                AttributeCompletionEntry::DirectiveAttribute {
                                    attribute: attr_name.clone(),
                                    class_name: ext.class_name.clone(),
                                    is_structural: false,
                                    is_in_scope: false,
                                    package_specifier: ext.package_specifier.clone(),
                                    file_path: ext.file_path.clone(),
                                }
                            });
                        }
                    }
                }
            }
        }
    }

    // Priority 3: Native HTML DOM schema bindings & events (`DomElementSchemaRegistry`)
    let ttc = compiler.get_template_type_checker();
    for dom_bind in ttc.get_potential_dom_bindings(tag_name) {
        if dom_bind.attribute == dom_bind.property {
            let key = format!("input:{}", dom_bind.property);
            table
                .entry(key)
                .or_insert(AttributeCompletionEntry::DomAttribute {
                    attribute: dom_bind.attribute,
                    property: dom_bind.property,
                });
        } else {
            let key = format!("input:{}", dom_bind.property);
            table
                .entry(key)
                .or_insert(AttributeCompletionEntry::DomProperty {
                    property: dom_bind.property,
                });
        }
    }
    for dom_ev in ttc.get_potential_dom_events(tag_name) {
        let key = format!("output:{dom_ev}");
        table
            .entry(key)
            .or_insert(AttributeCompletionEntry::DomEvent { event_name: dom_ev });
    }

    // Materialize LSP `CompletionItem`s with sort priority & optional auto-import `data`
    let mut items = Vec::new();
    for entry in table.into_values() {
        match entry {
            AttributeCompletionEntry::DirectiveInput {
                property_name,
                class_name,
                is_in_scope,
                package_specifier,
                file_path,
                two_way_supported,
                is_required,
            } => {
                let sort_prefix = if is_in_scope { "0_" } else { "2_" };
                let req_badge = if is_required { " (required)" } else { "" };
                let scope_badge = if is_in_scope { "" } else { " — auto-import" };
                let mut item = json!({
                    "label": format!("[{property_name}]"),
                    "kind": 10,
                    "detail": format!("(input) {class_name}.{property_name}{req_badge}{scope_badge}"),
                    "insertText": format!("[{property_name}]=\"$1\""),
                    "insertTextFormat": 2,
                    "sortText": format!("{sort_prefix}{property_name}")
                });
                if !is_in_scope {
                    item["data"] = build_auto_import_data(
                        &comp_file,
                        &class_name,
                        &file_path,
                        package_specifier.as_deref(),
                    );
                }
                items.push(item);

                if two_way_supported {
                    let mut two_way_item = json!({
                        "label": format!("[({property_name})]"),
                        "kind": 10,
                        "detail": format!("(two-way) {class_name}.{property_name}{scope_badge}"),
                        "insertText": format!("[({property_name})]=\"$1\""),
                        "insertTextFormat": 2,
                        "sortText": format!("{sort_prefix}0_{property_name}")
                    });
                    if !is_in_scope {
                        two_way_item["data"] = build_auto_import_data(
                            &comp_file,
                            &class_name,
                            &file_path,
                            package_specifier.as_deref(),
                        );
                    }
                    items.push(two_way_item);
                }
            }
            AttributeCompletionEntry::DirectiveOutput {
                event_name,
                class_name,
                is_in_scope,
                package_specifier,
                file_path,
            } => {
                let sort_prefix = if is_in_scope { "1_" } else { "3_" };
                let scope_badge = if is_in_scope { "" } else { " — auto-import" };
                let mut item = json!({
                    "label": format!("({event_name})"),
                    "kind": 23,
                    "detail": format!("(output) {class_name}.{event_name}{scope_badge}"),
                    "insertText": format!("({event_name})=\"$1\""),
                    "insertTextFormat": 2,
                    "sortText": format!("{sort_prefix}{event_name}")
                });
                if !is_in_scope {
                    item["data"] = build_auto_import_data(
                        &comp_file,
                        &class_name,
                        &file_path,
                        package_specifier.as_deref(),
                    );
                }
                items.push(item);
            }
            AttributeCompletionEntry::DirectiveAttribute {
                attribute,
                class_name,
                is_structural,
                is_in_scope,
                package_specifier,
                file_path,
            } => {
                let sort_prefix = if is_in_scope { "1_" } else { "3_" };
                let scope_badge = if is_in_scope { "" } else { " — auto-import" };
                let (label, insert_txt) = if is_structural {
                    (format!("*{attribute}"), format!("*{attribute}=\"$1\""))
                } else {
                    (attribute.clone(), attribute.clone())
                };
                let mut item = json!({
                    "label": label,
                    "kind": 10,
                    "detail": format!("(directive) {class_name}{scope_badge}"),
                    "insertText": insert_txt,
                    "insertTextFormat": 2,
                    "sortText": format!("{sort_prefix}{attribute}")
                });
                if !is_in_scope {
                    item["data"] = build_auto_import_data(
                        &comp_file,
                        &class_name,
                        &file_path,
                        package_specifier.as_deref(),
                    );
                }
                items.push(item);
            }
            AttributeCompletionEntry::DomAttribute { property, .. }
            | AttributeCompletionEntry::DomProperty { property } => {
                items.push(json!({
                    "label": format!("[{property}]"),
                    "kind": 10,
                    "detail": format!("(DOM property) {property}"),
                    "insertText": format!("[{property}]=\"$1\""),
                    "insertTextFormat": 2,
                    "sortText": format!("5_{property}")
                }));
            }
            AttributeCompletionEntry::DomEvent { event_name } => {
                items.push(json!({
                    "label": format!("({event_name})"),
                    "kind": 23,
                    "detail": format!("(DOM event) {event_name}"),
                    "insertText": format!("({event_name})=\"$1\""),
                    "insertTextFormat": 2,
                    "sortText": format!("6_{event_name}")
                }));
            }
        }
    }

    items
}

pub fn build_auto_import_data(
    component_ts_file: &str,
    symbol_name: &str,
    target_file_path: &str,
    package_specifier: Option<&str>,
) -> Value {
    json!({
        "kind": "autoImport",
        "componentTsFile": component_ts_file,
        "symbolName": symbol_name,
        "targetFilePath": target_file_path,
        "packageSpecifier": package_specifier
    })
}
