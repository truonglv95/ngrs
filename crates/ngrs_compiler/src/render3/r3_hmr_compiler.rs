//! Port of `@angular/compiler/src/render3/r3_hmr_compiler.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_hmr_compiler.ts`

use std::fmt::Write as _;

use crate::output::output_ast::{
    ArrowFunctionExpr, DYNAMIC_TYPE, DeclareFunctionStmt, DeclareVarStmt, DynamicImportExpr,
    Expression, ExternalReference, FnParam, ReadPropExpr, Statement, StmtModifier, import_expr,
    literal, literal_arr, variable,
};
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::dev_only_guarded_expression;

/// HMR dependency on a namespace import (e.g. `import * as i0 from '@angular/core'`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R3HmrNamespaceDependency {
    /// Module name of the import.
    pub module_name: String,

    /// Name under which to refer to the namespace inside HMR-related code.
    pub assigned_name: String,
}

/// Local symbol captured by HMR initializer and passed as a parameter into the HMR update function.
#[derive(Debug, Clone, PartialEq)]
pub struct R3HmrLocalDependency {
    pub name: String,
    pub runtime_representation: Expression,
}

/// Metadata necessary to compile HMR initialization and update code for a component class.
#[derive(Debug, Clone, PartialEq)]
pub struct R3HmrMetadata {
    /// Component class for which HMR is being enabled.
    pub r#type: Expression,

    /// Name of the component class.
    pub class_name: String,

    /// File path of the component class.
    pub file_path: String,

    /// Namespace imports captured and forwarded to the update callback.
    pub namespace_dependencies: Vec<R3HmrNamespaceDependency>,

    /// File-local dependencies captured and forwarded to the update callback.
    pub local_dependencies: Vec<R3HmrLocalDependency>,
}

/// A compiled static field definition and accompanying side-effect statements for
/// [`compile_hmr_update_callback`].
#[derive(Debug, Clone, PartialEq)]
pub struct R3HmrDefinition {
    pub name: String,
    pub initializer: Option<Expression>,
    pub statements: Vec<Statement>,
}

/// Percent-encodes `input` matching ECMAScript `encodeURIComponent` (ECMA-262 §19.2.6.4).
fn encode_uri_component(input: &str) -> String {
    let mut encoded = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        let is_unescaped = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if is_unescaped {
            encoded.push(byte as char);
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// Compiles the IIFE expression that initializes HMR for a component class.
pub fn compile_hmr_initializer(meta: &R3HmrMetadata) -> Expression {
    let module_name = "m";
    let data_name = "d";
    let timestamp_name = "t";
    let id_name = "id";
    let import_callback_name = format!("{}_HmrLoad", meta.class_name);
    let namespaces: Vec<Expression> = meta
        .namespace_dependencies
        .iter()
        .map(|dep| import_expr(ExternalReference::new(Some(dep.module_name.as_str()), None::<&str>)))
        .collect();

    // m.default
    let default_read = variable(module_name).prop("default");

    // ɵɵreplaceMetadata(Comp, m.default, [...namespaces], [...locals], import.meta, id)
    let replace_call = import_expr(Identifiers::replace_metadata()).call_fn(vec![
        meta.r#type.clone(),
        default_read.clone(),
        literal_arr(namespaces),
        literal_arr(
            meta.local_dependencies
                .iter()
                .map(|l| l.runtime_representation.clone())
                .collect(),
        ),
        variable("import").prop("meta"),
        variable(id_name),
    ]);

    // (m) => m.default && ɵɵreplaceMetadata(...)
    let replace_callback = Expression::ArrowFunction(ArrowFunctionExpr::new(
        vec![FnParam::new(module_name, Some(DYNAMIC_TYPE))],
        default_read.and(replace_call),
        Some(DYNAMIC_TYPE),
        None,
    ));

    // ɵɵgetReplaceMetadataURL(id, t, import.meta.url)
    let url = import_expr(Identifiers::get_replace_metadata_url()).call_fn(vec![
        variable(id_name),
        variable(timestamp_name),
        variable("import").prop("meta").prop("url"),
    ]);

    // function Cmp_HmrLoad(t) {
    //   import(/* @vite-ignore */ url).then((m) => m.default && ɵɵreplaceMetadata(...));
    // }
    let import_callback = Statement::DeclareFunction(DeclareFunctionStmt::new(
        &import_callback_name,
        vec![FnParam::new(timestamp_name, Some(DYNAMIC_TYPE))],
        vec![
            Expression::DynamicImport(DynamicImportExpr::new(
                url,
                None,
                Some("@vite-ignore".to_string()),
            ))
            .prop("then")
            .call_fn(vec![replace_callback])
            .to_stmt(),
        ],
        Some(DYNAMIC_TYPE),
        StmtModifier::Final,
        None,
        Vec::new(),
    ));

    // (d) => d.id === id && Cmp_HmrLoad(d.timestamp)
    let update_callback = Expression::ArrowFunction(ArrowFunctionExpr::new(
        vec![FnParam::new(data_name, Some(DYNAMIC_TYPE))],
        variable(data_name).prop("id").identical(variable(id_name)).and(
            variable(&import_callback_name).call_fn(vec![variable(data_name).prop("timestamp")]),
        ),
        Some(DYNAMIC_TYPE),
        None,
    ));

    // Cmp_HmrLoad(Date.now())
    let initial_call = variable(&import_callback_name)
        .call_fn(vec![variable("Date").prop("now").call_fn(Vec::new())]);

    // import.meta.hot
    let hot_read = variable("import").prop("meta").prop("hot");

    // import.meta.hot.on('angular:component-update', (d) => ...)
    let hot_listener = hot_read
        .clone()
        .prop("on")
        .call_fn(vec![literal("angular:component-update"), update_callback]);

    let encoded_id = encode_uri_component(&format!("{}@{}", meta.file_path, meta.class_name));

    Expression::ArrowFunction(ArrowFunctionExpr::new(
        Vec::new(),
        vec![
            Statement::DeclareVar(DeclareVarStmt::new(
                id_name,
                Some(literal(encoded_id)),
                None,
                StmtModifier::Final,
                None,
                Vec::new(),
            )),
            import_callback,
            dev_only_guarded_expression(initial_call).to_stmt(),
            dev_only_guarded_expression(hot_read.and(hot_listener)).to_stmt(),
        ],
        Some(DYNAMIC_TYPE),
        None,
    ))
    .call_fn(Vec::new())
}

/// Compiles the HMR metadata update callback function (`function Cmp_UpdateMetadata(...) { ... }`).
pub fn compile_hmr_update_callback(
    definitions: &[R3HmrDefinition],
    constant_statements: &[Statement],
    meta: &R3HmrMetadata,
) -> DeclareFunctionStmt {
    let namespaces = "ɵɵnamespaces";
    let mut params = vec![
        FnParam::new(&meta.class_name, Some(DYNAMIC_TYPE)),
        FnParam::new(namespaces, Some(DYNAMIC_TYPE)),
    ];

    for local in &meta.local_dependencies {
        params.push(FnParam::new(&local.name, Some(DYNAMIC_TYPE)));
    }

    let mut body: Vec<Statement> = Vec::new();

    for (i, ns_dep) in meta.namespace_dependencies.iter().enumerate() {
        body.push(Statement::DeclareVar(DeclareVarStmt::new(
            &ns_dep.assigned_name,
            Some(variable(namespaces).key(literal(i))),
            Some(DYNAMIC_TYPE),
            StmtModifier::Final,
            None,
            Vec::new(),
        )));
    }

    body.extend(constant_statements.iter().cloned());

    for field in definitions {
        if let Some(initializer) = &field.initializer {
            body.push(
                Expression::BinaryOperator(
                    ReadPropExpr::new(variable(&meta.class_name), &field.name, None, None)
                        .set(initializer.clone()),
                )
                .to_stmt(),
            );
            body.extend(field.statements.iter().cloned());
        }
    }

    DeclareFunctionStmt::new(
        format!("{}_UpdateMetadata", meta.class_name),
        params,
        body,
        Some(DYNAMIC_TYPE),
        StmtModifier::Final,
        None,
        Vec::new(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::JsEmitter;

    fn sample_hmr_meta() -> R3HmrMetadata {
        R3HmrMetadata {
            r#type: variable("AppCmp"),
            class_name: "AppCmp".to_string(),
            file_path: "src/app/app.component.ts".to_string(),
            namespace_dependencies: vec![R3HmrNamespaceDependency {
                module_name: "@angular/core".to_string(),
                assigned_name: "i0".to_string(),
            }],
            local_dependencies: vec![R3HmrLocalDependency {
                name: "ChildCmp".to_string(),
                runtime_representation: variable("ChildCmp"),
            }],
        }
    }

    #[test]
    fn compiles_hmr_initializer_expression() {
        let meta = sample_hmr_meta();
        let expr = compile_hmr_initializer(&meta);
        let js = JsEmitter::new().emit_statements(&[expr.to_stmt()]);
        assert_eq!(
            js,
            concat!(
                "import * as i0 from '@angular/core';\n",
                "(() => {\n",
                "  const id = 'src%2Fapp%2Fapp.component.ts%40AppCmp';\n",
                "  function AppCmp_HmrLoad(t) {\n",
                "    import(/* @vite-ignore */ i0.ɵɵgetReplaceMetadataURL(id,t,import.meta.url)).then((m) => (m.default && i0.ɵɵreplaceMetadata(AppCmp,m.default,[i0],[ChildCmp],import.meta,id)));\n",
                "  }\n",
                "  (((typeof ngDevMode === 'undefined') || ngDevMode) && AppCmp_HmrLoad(Date.now()));\n",
                "  (((typeof ngDevMode === 'undefined') || ngDevMode) && (import.meta.hot && import.meta.hot.on('angular:component-update',(d) => ((d.id === id) && AppCmp_HmrLoad(d.timestamp)))));\n",
                "})();"
            )
        );
    }

    #[test]
    fn compiles_hmr_update_callback_function() {
        let meta = sample_hmr_meta();
        let const_stmt = Statement::DeclareVar(DeclareVarStmt::new(
            "_c0",
            Some(literal_arr(vec![literal("box")])),
            None,
            StmtModifier::Final,
            None,
            Vec::new(),
        ));
        let defs = vec![
            R3HmrDefinition {
                name: "ɵcmp".to_string(),
                initializer: Some(variable("i0").prop("ɵɵdefineComponent").call_fn(vec![])),
                statements: vec![variable("i0").prop("ɵsetClassMetadata").call_fn(vec![]).to_stmt()],
            },
            R3HmrDefinition {
                name: "ɵunused".to_string(),
                initializer: None,
                statements: vec![variable("neverCalled").call_fn(vec![]).to_stmt()],
            },
        ];

        let update_fn = compile_hmr_update_callback(&defs, &[const_stmt], &meta);
        let js = JsEmitter::new().emit_statements(&[Statement::DeclareFunction(update_fn)]);
        assert_eq!(
            js,
            concat!(
                "function AppCmp_UpdateMetadata(AppCmp, ɵɵnamespaces, ChildCmp) {\n",
                "  const i0 = ɵɵnamespaces[0];\n",
                "  const _c0 = ['box'];\n",
                "  (AppCmp.ɵcmp = i0.ɵɵdefineComponent());\n",
                "  i0.ɵsetClassMetadata();\n",
                "}"
            )
        );
    }
}
