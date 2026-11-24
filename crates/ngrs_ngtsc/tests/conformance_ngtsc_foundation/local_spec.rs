//! 1:1 Conformance tests for `@angular/compiler-cli/src/ngtsc/scope/test/local_spec.ts`.

use std::rc::Rc;

use ngrs_compiler::render3::view::t2_api::MatchSource;
use ngrs_ngtsc::imports::{Reference, ReferenceEmitter};
use ngrs_ngtsc::metadata::{
    DirectiveMeta, LocalMetadataRegistry, MetaKind, MetadataRegistry, NgModuleMeta, PipeMeta,
};
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::scope::{
    DtsModuleScopeResolver, ExportScope, LocalModuleScopeRegistry, ScopeData,
};
use pretty_assertions::assert_eq;

use crate::util::parse_standalone_ts;

struct MockDtsModuleScopeResolver;

impl DtsModuleScopeResolver for MockDtsModuleScopeResolver {
    fn resolve(&self, _ref: &Reference<ClassDeclaration>) -> Option<ExportScope> {
        None
    }
}

fn fake_directive(ref_: Reference<ClassDeclaration>) -> DirectiveMeta {
    let name = ref_.debug_name().unwrap().to_owned();
    let is_component = name.starts_with("Cmp");
    let mut meta = DirectiveMeta::new(ref_);
    meta.match_source = MatchSource::Selector;
    meta.selector = Some(format!("[{name}]"));
    meta.is_component = is_component;
    meta.is_standalone = false;
    meta
}

fn fake_pipe(ref_: Reference<ClassDeclaration>) -> PipeMeta {
    let name = ref_.debug_name().unwrap().to_owned();
    PipeMeta {
        kind: MetaKind::Pipe,
        r#ref: ref_,
        name: Some(name),
        name_expr: None,
        is_standalone: false,
        is_pure: false,
        decorator: None,
        is_explicitly_deferred: false,
        deferred_blocks: None,
    }
}

fn make_fake_ref(
    name: &str,
    local_registry: &LocalMetadataRegistry,
) -> Reference<ClassDeclaration> {
    let file_name = format!("/{name}.ts");
    let code = format!("export class {name} {{}}");
    let sf = parse_standalone_ts(&file_name, &code);
    let clazz = ClassDeclaration::try_from_node(sf.statements().nodes()[0]).unwrap();
    let ref_ = Reference::new(clazz);
    if name.starts_with("Dir") || name.starts_with("Cmp") {
        local_registry.register_directive_metadata(fake_directive(ref_.clone()));
    } else if name.starts_with("Pipe") {
        local_registry.register_pipe_metadata(fake_pipe(ref_.clone()));
    }
    ref_
}

fn register_ng_module(
    local_registry: &LocalMetadataRegistry,
    scope_registry: &LocalModuleScopeRegistry<'_>,
    module_ref: Reference<ClassDeclaration>,
    declarations: Vec<Reference<ClassDeclaration>>,
    imports: Vec<Reference<ClassDeclaration>>,
    exports: Vec<Reference<ClassDeclaration>>,
) {
    let meta = NgModuleMeta {
        kind: MetaKind::NgModule,
        r#ref: module_ref,
        declarations,
        imports,
        exports,
        schemas: Vec::new(),
        is_poisoned: false,
        raw_declarations: None,
        raw_imports: None,
        raw_exports: None,
        decorator: None,
        may_declare_providers: false,
    };
    local_registry.register_ng_module_metadata(meta.clone());
    scope_registry.register_ng_module_metadata(meta);
}

fn make_registries() -> (Rc<LocalMetadataRegistry>, LocalModuleScopeRegistry<'static>) {
    let local_registry = Rc::new(LocalMetadataRegistry::new());
    let scope_registry = LocalModuleScopeRegistry::new(
        Rc::clone(&local_registry),
        Rc::clone(&local_registry),
        MockDtsModuleScopeResolver,
        ReferenceEmitter::new(Vec::new()),
        None,
    );
    (local_registry, scope_registry)
}

fn scope_to_refs(scope_data: &ScopeData) -> Vec<Reference<ClassDeclaration>> {
    let mut refs: Vec<Reference<ClassDeclaration>> = scope_data
        .dependencies
        .iter()
        .map(|dep| dep.ref_().clone())
        .collect();
    refs.sort_by(|a, b| a.debug_name().unwrap().cmp(b.debug_name().unwrap()));
    refs
}

#[test]
fn local_module_scope_registry_should_produce_an_accurate_local_module_scope_for_a_basic_ng_module()
{
    let (local_registry, scope_registry) = make_registries();
    let dir1 = make_fake_ref("Dir1", &local_registry);
    let dir2 = make_fake_ref("Dir2", &local_registry);
    let pipe1 = make_fake_ref("Pipe1", &local_registry);
    let module = make_fake_ref("Module", &local_registry);

    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module.node.clone()),
        vec![dir1.clone(), dir2.clone(), pipe1.clone()],
        Vec::new(),
        vec![dir1.clone(), pipe1.clone()],
    );

    let scope = scope_registry.get_scope_of_module(&module.node).unwrap();
    assert_eq!(scope_to_refs(&scope.compilation), vec![dir1.clone(), dir2, pipe1.clone()]);
    assert_eq!(scope_to_refs(&scope.exported), vec![dir1, pipe1]);
}

#[test]
fn local_module_scope_registry_should_produce_accurate_local_module_scopes_for_a_complex_module_chain()
{
    let (local_registry, scope_registry) = make_registries();
    let dir_a = make_fake_ref("DirA", &local_registry);
    let dir_b = make_fake_ref("DirB", &local_registry);
    let dir_ci = make_fake_ref("DirCI", &local_registry);
    let dir_ce = make_fake_ref("DirCE", &local_registry);
    let module_a = make_fake_ref("ModuleA", &local_registry);
    let module_b = make_fake_ref("ModuleB", &local_registry);
    let module_c = make_fake_ref("ModuleC", &local_registry);

    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_a.node.clone()),
        vec![dir_a.clone()],
        vec![module_b.clone()],
        Vec::new(),
    );
    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_b.node.clone()),
        vec![dir_b.clone()],
        Vec::new(),
        vec![module_c.clone(), dir_b.clone()],
    );
    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_c.node.clone()),
        vec![dir_ci, dir_ce.clone()],
        Vec::new(),
        vec![dir_ce.clone()],
    );

    let scope_a = scope_registry.get_scope_of_module(&module_a.node).unwrap();
    assert_eq!(scope_to_refs(&scope_a.compilation), vec![dir_a, dir_b, dir_ce]);
    assert_eq!(scope_to_refs(&scope_a.exported), Vec::new());
}

#[test]
fn local_module_scope_registry_should_not_treat_exported_modules_as_imported() {
    let (local_registry, scope_registry) = make_registries();
    let dir = make_fake_ref("Dir", &local_registry);
    let module_a = make_fake_ref("ModuleA", &local_registry);
    let module_b = make_fake_ref("ModuleB", &local_registry);

    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_a.node.clone()),
        Vec::new(),
        Vec::new(),
        vec![module_b.clone()],
    );
    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_b.node.clone()),
        vec![dir.clone()],
        Vec::new(),
        vec![dir.clone()],
    );

    let scope_a = scope_registry.get_scope_of_module(&module_a.node).unwrap();
    assert_eq!(scope_to_refs(&scope_a.compilation), Vec::new());
    assert_eq!(scope_to_refs(&scope_a.exported), vec![dir]);
}

#[test]
fn local_module_scope_registry_should_deduplicate_declarations_and_exports() {
    let (local_registry, scope_registry) = make_registries();
    let dir_a = make_fake_ref("DirA", &local_registry);
    let module_a = make_fake_ref("ModuleA", &local_registry);
    let dir_b = make_fake_ref("DirB", &local_registry);
    let module_b = make_fake_ref("ModuleB", &local_registry);
    let module_c = make_fake_ref("ModuleC", &local_registry);

    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_a.node.clone()),
        vec![dir_a.clone(), dir_a.clone()],
        vec![module_b.clone(), module_c.clone()],
        vec![dir_a.clone(), dir_a.clone(), dir_b.clone(), module_b.clone()],
    );
    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_b.node.clone()),
        vec![dir_b.clone()],
        Vec::new(),
        vec![dir_b.clone()],
    );
    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_c.node.clone()),
        Vec::new(),
        Vec::new(),
        vec![module_b],
    );

    let scope = scope_registry.get_scope_of_module(&module_a.node).unwrap();
    assert_eq!(scope_to_refs(&scope.compilation), vec![dir_a.clone(), dir_b.clone()]);
    assert_eq!(scope_to_refs(&scope.exported), vec![dir_a, dir_b]);
}

#[test]
fn local_module_scope_registry_should_preserve_reference_identities_in_module_metadata() {
    let (local_registry, scope_registry) = make_registries();
    let dir = make_fake_ref("Dir", &local_registry);
    let module = make_fake_ref("Module", &local_registry);
    let id_sf = parse_standalone_ts("/id.ts", "var id;");

    let id_var = id_sf.statements().nodes()[0];
    let id = id_var
        .as_variable_statement()
        .declaration_list()
        .as_variable_declaration_list()
        .declarations()
        .nodes()[0]
        .name()
        .unwrap();

    let mut dir_in_module = Reference::new(dir.node);
    dir_in_module.add_identifier(id);

    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module.node.clone()),
        vec![dir_in_module],
        Vec::new(),
        Vec::new(),
    );

    let scope = scope_registry.get_scope_of_module(&module.node).unwrap();
    assert_eq!(
        scope.compilation.dependencies[0].ref_().get_identity_in(id_sf),
        Some(id)
    );
}

#[test]
fn local_module_scope_registry_should_allow_directly_exporting_a_directive_via_imported_module() {
    let (local_registry, scope_registry) = make_registries();
    let dir = make_fake_ref("Dir", &local_registry);
    let module_a = make_fake_ref("ModuleA", &local_registry);
    let module_b = make_fake_ref("ModuleB", &local_registry);

    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_a.node.clone()),
        Vec::new(),
        vec![module_b.clone()],
        vec![dir.clone()],
    );
    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_b.node.clone()),
        vec![dir.clone()],
        Vec::new(),
        vec![dir.clone()],
    );

    let scope_a = scope_registry.get_scope_of_module(&module_a.node).unwrap();
    assert_eq!(scope_to_refs(&scope_a.exported), vec![dir]);
}

#[test]
fn local_module_scope_registry_should_not_allow_directly_exporting_a_directive_thats_not_imported()
{
    let (local_registry, scope_registry) = make_registries();
    let dir = make_fake_ref("Dir", &local_registry);
    let module_a = make_fake_ref("ModuleA", &local_registry);
    let module_b = make_fake_ref("ModuleB", &local_registry);

    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_a.node.clone()),
        Vec::new(),
        Vec::new(),
        vec![dir.clone()],
    );
    register_ng_module(
        &local_registry,
        &scope_registry,
        Reference::new(module_b.node.clone()),
        vec![dir.clone()],
        Vec::new(),
        vec![dir],
    );

    assert!(
        scope_registry
            .get_scope_of_module(&module_a.node)
            .unwrap()
            .compilation
            .is_poisoned
    );
    assert!(scope_registry.get_diagnostics_of_module(&module_a.node).is_some());
    assert!(scope_registry.get_diagnostics_of_module(&module_b.node).is_none());
}
