//! Phase 5 Comprehensive End-to-End Tests:
//! 1. Real `tsrs_checker` Template Type Checking & External `.html` Span Mapping (`TS2322`, `TS2339`, and valid 0-diagnostic check)
//! 2. DOM Schema & Out-of-Band Diagnostics (`NG8001`, `NG8002`, `NG8003`, `NG8004`)
//! 3. Extended Template Diagnostics (`NG8101`, `NG8103`, `NG8104`, `NG8111`, `NG8112`)
//! 4. Template Symbol Builder, Indexer (`IndexedComponent`), API Docs Extractor (`DocEntry` JSON), and Shims (`ShimAdapter`, `ShimReferenceTagger`, `TypeCheckShimGenerator`)

use std::sync::Arc;

use ngrs_compiler::render3::r3_ast;
use ngrs_ngtsc::core::{DEFAULT_ANGULAR_CORE_DTS, NgCompiler, NgCompilerOptions};
use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnostic, NgDiagnosticCategory, ng_error_code};
use ngrs_ngtsc::docs::{DocEntry, EntryType, JsDocTagEntry, MemberTags};
use ngrs_ngtsc::file_system::testing::MockFileSystemPosix;
use ngrs_ngtsc::file_system::{
    AbsoluteFsPath, FileSystem, NgtscCompilerHost, set_file_system,
};
use ngrs_ngtsc::indexer::{IdentifierKind, TargetNode, TopLevelIdentifier};
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::shims::{
    ShimAdapter, ShimReferenceTagger, is_file_shim_source_file, is_shim, make_shim_file_name,
    retag_ts_file, untag_ts_file,
};
use ngrs_ngtsc::typecheck::api::{
    BindingTargetSymbol, OptimizeFor, ReferenceSymbolTarget, Symbol, SymbolKind,
};
use ngrs_ngtsc::typecheck::TypeCheckShimGenerator;
use pretty_assertions::assert_eq;
use tsrs_ast::is_function_declaration;
use tsrs_checker::TypeFormatFlags;
use tsrs_compiler::{
    Context as TsCompilerContext, ProgramOptions, new_compiler_host, new_program,
};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    tspath::ComparePathsOptions,
};
use tsrs_tsoptions::new_parsed_command_line;
use tsrs_vfs::{FS, bundled, vfstest};

/// Builds strict [`NgCompilerOptions`] adhering to Mandatory TSRS Safety Rule #1:
/// `no_lib: Tristate::True, single_threaded: Tristate::True` on `CompilerOptions`.
fn make_strict_options() -> NgCompilerOptions {
    let ts_options = P::new(CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        experimental_decorators: Tristate::True,
        strict: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    });
    let mut opts = NgCompilerOptions::with_ts_options(ts_options);
    opts.strict_templates = true;
    opts
}

fn find_class(compiler: &NgCompiler, file_path: &str, class_name: &str) -> ClassDeclaration {
    let sf = compiler
        .program()
        .get_source_file(file_path)
        .unwrap_or_else(|| panic!("expected SourceFile {file_path}"));
    sf.statements()
        .nodes()
        .iter()
        .copied()
        .filter_map(ClassDeclaration::try_from_node)
        .find(|cls| cls.name == class_name)
        .unwrap_or_else(|| panic!("expected class {class_name} in {file_path}"))
}

fn diag_snippet<'a>(source: &'a str, diag: &NgDiagnostic) -> &'a str {
    let start = diag.start.expect("diagnostic start offset") as usize;
    let len = diag.length.expect("diagnostic span length") as usize;
    &source[start..start + len]
}

// ============================================================================
// Test 1 — Real `tsrs_checker` Template Type Checking & Span Mapping
// ============================================================================

#[test]
fn test1_real_tsrs_checker_template_type_checking_and_external_html_span_mapping() {
    let counter_ts = r"
import { Component, Input } from '@angular/core';

@Component({
    selector: 'app-counter',
    template: '<span>{{ count }}</span>',
})
export class CounterComponent {
    @Input() count: number = 0;
}
";

    let invalid_user_card_html =
        "<app-counter [count]=\"'not-a-number'\" />\n<p>{{ unknownProp }}</p>\n";

    let user_card_ts = r"
import { Component } from '@angular/core';
import { CounterComponent } from './counter.component';

@Component({
    selector: 'app-user-card',
    imports: [CounterComponent],
    templateUrl: './user-card.component.html',
})
export class UserCardComponent {}
";

    let files = &[
        ("/src/counter.component.ts", counter_ts),
        ("/src/user-card.component.html", invalid_user_card_html),
        ("/src/user-card.component.ts", user_card_ts),
    ];

    let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, make_strict_options());
    let diags = compiler.get_diagnostics();

    // 1. Verify `tsrs_checker` catches the real TypeScript input type mismatch (`TS2322`)
    //    AND maps the diagnostic back to `/src/user-card.component.html` with exact byte offsets!
    let type_mismatch = diags
        .iter()
        .find(|d| d.code == 2322)
        .unwrap_or_else(|| panic!("Expected TS2322 from tsrs_checker, got: {diags:#?}"));
    assert_eq!(type_mismatch.category, NgDiagnosticCategory::Error);
    assert!(
        type_mismatch
            .flatten_message()
            .contains("Type 'string' is not assignable to type 'number'"),
        "Unexpected TS2322 message: {}",
        type_mismatch.flatten_message()
    );
    assert_eq!(
        type_mismatch.file_name.as_deref(),
        Some("/src/user-card.component.html")
    );
    assert_eq!(
        type_mismatch.file.map(|sf| sf.file_name().to_owned()).as_deref(),
        Some("/src/user-card.component.html")
    );
    let expected_count_offset = invalid_user_card_html
        .find("[count]")
        .expect("[count] in template") as u32;
    let actual_start = type_mismatch.start.expect("TS2322 start");
    let snippet = diag_snippet(invalid_user_card_html, type_mismatch);
    assert!(
        (actual_start == expected_count_offset && snippet == "[count]")
            || (actual_start == expected_count_offset + 1 && snippet == "count"),
        "Expected TS2322 span on `[count]` or `count` in user-card.component.html, got start={actual_start}, snippet={snippet:?}"
    );
    assert!(
        type_mismatch.related_information.iter().any(|rel| {
            rel.file_name.as_deref() == Some("/src/user-card.component.ts")
                && rel.message_text.contains("UserCardComponent")
        }),
        "Expected related_information pointing back to UserCardComponent, got: {:#?}",
        type_mismatch.related_information
    );

    // 2. Verify `tsrs_checker` catches nonexistent property `{{ unknownProp }}` (`TS2339`)
    //    AND maps exact offset/length back to `unknownProp` in `/src/user-card.component.html`!
    let unknown_prop_diag = diags
        .iter()
        .find(|d| d.code == 2339)
        .unwrap_or_else(|| panic!("Expected TS2339 from tsrs_checker, got: {diags:#?}"));
    assert_eq!(unknown_prop_diag.category, NgDiagnosticCategory::Error);
    assert!(
        unknown_prop_diag
            .flatten_message()
            .contains("Property 'unknownProp' does not exist on type 'UserCardComponent'"),
        "Unexpected TS2339 message: {}",
        unknown_prop_diag.flatten_message()
    );
    assert_eq!(
        unknown_prop_diag.file_name.as_deref(),
        Some("/src/user-card.component.html")
    );
    let expected_prop_offset = invalid_user_card_html
        .find("unknownProp")
        .expect("unknownProp in template") as u32;
    assert_eq!(unknown_prop_diag.start, Some(expected_prop_offset));
    assert_eq!(unknown_prop_diag.length, Some("unknownProp".len() as u32));
    assert_eq!(
        diag_snippet(invalid_user_card_html, unknown_prop_diag),
        "unknownProp"
    );

    // 3. Verify valid external template `<app-counter [count]="42" />` produces 0 diagnostics!
    let valid_files = &[
        ("/src/counter.component.ts", counter_ts),
        (
            "/src/user-card.component.html",
            "<app-counter [count]=\"42\" />\n",
        ),
        ("/src/user-card.component.ts", user_card_ts),
    ];
    let (mut valid_compiler, _valid_fs) =
        NgCompiler::from_files_in_memory(valid_files, make_strict_options());
    let valid_diags = valid_compiler.get_diagnostics();
    assert!(
        valid_diags.is_empty(),
        "Expected 0 diagnostics for valid template `<app-counter [count]=\"42\" />`, got: {valid_diags:#?}"
    );
}

// ============================================================================
// Test 2 — DOM Schema & Out-of-Band Diagnostics
// ============================================================================

#[test]
fn test2_dom_schema_and_out_of_band_diagnostics() {
    let html = concat!(
        "<unknown-widget />\n",
        "<div [nonExistentDomProp]=\"123\"></div>\n",
        "<p>{{ title | missingPipe }}</p>\n",
        "<section #r=\"unknownExport\"></section>\n",
    );

    let comp_ts = r"
import { Component } from '@angular/core';

@Component({
    selector: 'app-oob-host',
    templateUrl: './oob-host.component.html',
})
export class OobHostComponent {
    title = 'Hello Angular';
}
";

    let files = &[
        ("/src/oob-host.component.html", html),
        ("/src/oob-host.component.ts", comp_ts),
    ];

    let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, make_strict_options());
    let diags = compiler.get_diagnostics();

    // 1. `<unknown-widget />` -> NG8001 (`SchemaInvalidElement`)
    let ng8001 = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::SchemaInvalidElement))
        .unwrap_or_else(|| panic!("Expected NG8001 SchemaInvalidElement, got: {diags:#?}"));
    assert_eq!(ng8001.category, NgDiagnosticCategory::Error);
    assert_eq!(ng8001.file_name.as_deref(), Some("/src/oob-host.component.html"));
    assert!(ng8001.flatten_message().contains("'unknown-widget' is not a known element"));
    assert!(diag_snippet(html, ng8001).contains("unknown-widget"));

    // 2. `<div [nonExistentDomProp]="123"></div>` -> NG8002 (`SchemaInvalidAttribute`)
    let ng8002 = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::SchemaInvalidAttribute))
        .unwrap_or_else(|| panic!("Expected NG8002 SchemaInvalidAttribute, got: {diags:#?}"));
    assert_eq!(ng8002.category, NgDiagnosticCategory::Error);
    assert_eq!(ng8002.file_name.as_deref(), Some("/src/oob-host.component.html"));
    assert!(
        ng8002
            .flatten_message()
            .contains("Can't bind to 'nonExistentDomProp' since it isn't a known property of 'div'")
    );
    assert!(diag_snippet(html, ng8002).contains("nonExistentDomProp"));

    // 3. `{{ title | missingPipe }}` -> NG8004 (`MissingPipe`)
    let ng8004 = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::MissingPipe))
        .unwrap_or_else(|| panic!("Expected NG8004 MissingPipe, got: {diags:#?}"));
    assert_eq!(ng8004.category, NgDiagnosticCategory::Error);
    assert_eq!(ng8004.file_name.as_deref(), Some("/src/oob-host.component.html"));
    assert!(ng8004.flatten_message().contains("No pipe found with name 'missingPipe'"));
    assert_eq!(diag_snippet(html, ng8004), "missingPipe");

    // 4. `#r="unknownExport"` -> NG8003 (`MissingReferenceTarget`)
    let ng8003 = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::MissingReferenceTarget))
        .unwrap_or_else(|| panic!("Expected NG8003 MissingReferenceTarget, got: {diags:#?}"));
    assert_eq!(ng8003.category, NgDiagnosticCategory::Error);
    assert_eq!(ng8003.file_name.as_deref(), Some("/src/oob-host.component.html"));
    assert!(
        ng8003
            .flatten_message()
            .contains("No directive found with exportAs 'unknownExport'")
    );
    assert_eq!(diag_snippet(html, ng8003), "unknownExport");
}

// ============================================================================
// Test 3 — Extended Template Diagnostics
// ============================================================================

#[test]
fn test3_extended_template_diagnostics() {
    let html = concat!(
        "<input ([value])=\"name\" />\n",
        "@let unusedVar = 123;\n",
        "<button (click)=\"() => onSave()\">Save</button>\n",
        "<div class.active=\"true\"></div>\n",
        "<p *ngIf=\"show\">Conditional</p>\n",
    );

    let comp_ts = r"
import { Component } from '@angular/core';

@Component({
    selector: 'app-extended-checks',
    templateUrl: './extended-checks.component.html',
})
export class ExtendedChecksComponent {
    name = 'Ada';
    show = true;
    onSave(): void {}
}
";

    let files = &[
        ("/src/extended-checks.component.html", html),
        ("/src/extended-checks.component.ts", comp_ts),
    ];

    let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, make_strict_options());
    let diags = compiler.get_diagnostics();

    // 1. Invalid banana-in-box `<input ([value])="name" />` -> NG8101
    let ng8101 = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::InvalidBananaInBox))
        .unwrap_or_else(|| panic!("Expected NG8101 InvalidBananaInBox, got: {diags:#?}"));
    assert_eq!(ng8101.category, NgDiagnosticCategory::Warning);
    assert_eq!(
        ng8101.file_name.as_deref(),
        Some("/src/extended-checks.component.html")
    );
    assert!(ng8101.flatten_message().contains("[(value)]=\"name\""));
    assert_eq!(diag_snippet(html, ng8101), "([value])=\"name\"");

    // 2. Unused `@let unusedVar = 123;` -> NG8112
    let ng8112 = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::UnusedLetDeclaration))
        .unwrap_or_else(|| panic!("Expected NG8112 UnusedLetDeclaration, got: {diags:#?}"));
    assert_eq!(ng8112.category, NgDiagnosticCategory::Warning);
    assert!(
        ng8112
            .flatten_message()
            .contains("@let unusedVar is declared but its value is never read")
    );
    assert_eq!(diag_snippet(html, ng8112), "@let unusedVar = 123;");

    // 3. Arrow function in event listener `(click)="() => onSave()"` -> NG8111
    let ng8111 = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::UninvokedFunctionInEventBinding))
        .unwrap_or_else(|| {
            panic!("Expected NG8111 UninvokedFunctionInEventBinding, got: {diags:#?}")
        });
    assert_eq!(ng8111.category, NgDiagnosticCategory::Warning);
    assert!(
        ng8111
            .flatten_message()
            .contains("Arrow function will not be invoked in this event listener.")
    );
    assert_eq!(diag_snippet(html, ng8111), "(click)=\"() => onSave()\"");

    // 4. Text attribute not binding `class.active="true"` -> NG8104
    let ng8104 = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::TextAttributeNotBinding))
        .unwrap_or_else(|| panic!("Expected NG8104 TextAttributeNotBinding, got: {diags:#?}"));
    assert_eq!(ng8104.category, NgDiagnosticCategory::Warning);
    assert!(ng8104.flatten_message().contains("[class.active]=\"true\""));
    assert_eq!(diag_snippet(html, ng8104), "class.active=\"true\"");

    // 5. `*ngIf="show"` without `NgIf` imported -> NG8103
    let ng8103 = diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::MissingControlFlowDirective))
        .unwrap_or_else(|| panic!("Expected NG8103 MissingControlFlowDirective, got: {diags:#?}"));
    assert_eq!(ng8103.category, NgDiagnosticCategory::Warning);
    assert!(ng8103.flatten_message().contains("*ngIf"));
    assert!(ng8103.flatten_message().contains("NgIf"));
    assert_eq!(diag_snippet(html, ng8103), "ngIf");
}

// ============================================================================
// Test 4 — Template Symbol Builder, Indexer, API Docs Extractor & Shims
// ============================================================================

#[test]
fn test4_template_symbol_builder_indexer_api_docs_extractor_and_shims() {
    let public_api_ts = r#"
import { Component, Directive, EventEmitter, Input, Output, Pipe, PipeTransform, input, output } from '@angular/core';

/**
 * Formats a user handle with a leading `@` prefix.
 * @publicApi
 */
@Pipe({ name: 'handleTag' })
export class HandleTagPipe implements PipeTransform {
    transform(username: string): string {
        return '@' + username;
    }
}

/**
 * Highlights interactive badges.
 * @publicApi
 * @see {@link BadgeComponent}
 */
@Directive({
    selector: '[appHighlight]',
    exportAs: 'appHighlight',
})
export class HighlightDirective {
    /** Highlight accent color. */
    @Input('appHighlight') accentColor: string = 'gold';

    /** Emits when pointer enters the host. */
    @Output() highlighted = new EventEmitter<boolean>();
}

/**
 * Displays a compact status badge.
 * @publicApi
 */
@Component({
    selector: 'app-badge',
    template: '<span class="badge">{{ label }}</span>',
})
export class BadgeComponent {
    /** Required badge label text. */
    @Input({ required: true }) label: string = '';

    /** Optional badge count signal input. */
    count = input<number>(0);

    /** Fired when the badge is clicked. */
    selected = output<string>();
}

/**
 * Renders a user profile header with formatted handle and interactive badge.
 * @publicApi
 * @deprecated Prefer `ProfileCardV2Component` in new screens.
 */
@Component({
    selector: 'app-profile-header',
    imports: [BadgeComponent, HighlightDirective, HandleTagPipe],
    template: `@let formatted = username | handleTag;<app-badge #badgeEl [label]="formatted" [count]="badgeCount" (selected)="onBadgeSelected($event)" [appHighlight]="'cyan'" #hl="appHighlight"></app-badge>`,
})
export class ProfileHeaderComponent {
    /** Raw account username. */
    @Input() username: string = 'ada';

    /** Unread notifications count. */
    badgeCount: number = 3;

    /** Fired when user selects the profile badge. */
    badgePicked = output<string>();

    onBadgeSelected(tag: string): void {
        this.badgePicked.emit(tag);
    }
}
"#;

    let files = &[("/src/public_api.ts", public_api_ts)];
    let mut symbol_opts = make_strict_options();
    symbol_opts.enable_template_type_checker = true;
    let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, symbol_opts);

    // 0. Clean compilation with 0 diagnostics!
    let diags = compiler.get_diagnostics();
    assert!(
        diags.is_empty(),
        "Expected 0 diagnostics on valid public_api.ts, got: {diags:#?}"
    );

    let pipe_cls = find_class(&compiler, "/src/public_api.ts", "HandleTagPipe");
    let dir_cls = find_class(&compiler, "/src/public_api.ts", "HighlightDirective");
    let badge_cls = find_class(&compiler, "/src/public_api.ts", "BadgeComponent");
    let profile_cls = find_class(&compiler, "/src/public_api.ts", "ProfileHeaderComponent");

    // ------------------------------------------------------------------------
    // Part A: Template Symbol Builder (`get_type_check_block`, `get_symbol_of_node`, `get_type_of_symbol`)
    // ------------------------------------------------------------------------
    {
        let ttc = compiler.get_template_type_checker();

        // Verify TCB AST node & `.ngtypecheck.ts` shim tracking
        let tcb_node = ttc
            .get_type_check_block(&profile_cls)
            .expect("TCB FunctionDeclaration for ProfileHeaderComponent");
        assert!(is_function_declaration(tcb_node));

        let shim_path =
            TypeCheckShimGenerator::shim_for(&AbsoluteFsPath::new_unchecked("/src/public_api.ts"));
        assert!(ttc.is_tracked_type_check_file(&shim_path));

        let tpl_nodes = ttc
            .get_template(&profile_cls, OptimizeFor::SingleFile)
            .expect("parsed template AST for ProfileHeaderComponent");
        assert_eq!(tpl_nodes.len(), 2);

        let r3_ast::Node::LetDeclaration(let_decl) = &tpl_nodes[0] else {
            panic!("Expected LetDeclaration at tpl_nodes[0], got: {:?}", tpl_nodes[0]);
        };
        let r3_ast::Node::Element(badge_el) = &tpl_nodes[1] else {
            panic!("Expected Element at tpl_nodes[1], got: {:?}", tpl_nodes[1]);
        };

        // 1. `@let formatted = username | handleTag;` -> `Symbol::LetDeclaration` + type `string`
        let let_sym = ttc
            .get_symbol_of_node(let_decl.into(), &profile_cls)
            .expect("Symbol for @let formatted");
        assert_eq!(let_sym.kind(), SymbolKind::LetDeclaration);
        let let_ts_type = ttc
            .get_type_of_symbol(&let_sym)
            .expect("tsrs Type for @let formatted");
        {
            let tc_prog = ttc.get_type_check_program();
            let ctx = TsCompilerContext::default();
            let mut checker = tc_prog.get_type_checker(&ctx);
            assert_eq!(
                checker.type_to_string_ex_exported(
                    let_ts_type,
                    None,
                    TypeFormatFlags::NoTruncation,
                    None
                ),
                "string"
            );
        }

        // 2. Pipe expression `username | handleTag` -> `Symbol::Pipe`
        let pipe_sym = ttc
            .get_symbol_of_node((&let_decl.value).into(), &profile_cls)
            .expect("Symbol for pipe expression");
        let Symbol::Pipe(pipe_sym_inner) = &pipe_sym else {
            panic!("Expected Symbol::Pipe, got: {pipe_sym:#?}");
        };
        assert!(pipe_sym_inner.class_symbol.is_pipe_class_symbol);

        // 3. `<app-badge ...>` -> `Symbol::Element` with `BadgeComponent` & `HighlightDirective`
        let el_sym = ttc
            .get_symbol_of_node(badge_el.into(), &profile_cls)
            .expect("Symbol for <app-badge>");
        let Symbol::Element(el_sym_inner) = &el_sym else {
            panic!("Expected Symbol::Element, got: {el_sym:#?}");
        };
        let matched_dir_names: Vec<&str> = el_sym_inner
            .directives
            .iter()
            .map(|d| d.r#ref.name.as_str())
            .collect();
        assert!(matched_dir_names.contains(&"BadgeComponent"));
        assert!(matched_dir_names.contains(&"HighlightDirective"));

        // 4. `[label]="formatted"` -> `Symbol::InputBinding` targeting `BadgeComponent`
        let label_input = badge_el
            .inputs
            .iter()
            .find(|i| i.name == "label")
            .expect("[label] BoundAttribute");
        let label_sym = ttc
            .get_symbol_of_node(label_input.into(), &profile_cls)
            .expect("Symbol for [label]");
        let Symbol::InputBinding(label_binding) = label_sym else {
            panic!("Expected Symbol::InputBinding, got: {label_sym:#?}");
        };
        assert!(matches!(
            &label_binding.bindings[0].target,
            BindingTargetSymbol::Directive(d) if d.r#ref.name == "BadgeComponent" && d.is_component
        ));

        // 5. `(selected)="onBadgeSelected($event)"` -> `Symbol::OutputBinding` targeting `BadgeComponent`
        let selected_output = badge_el
            .outputs
            .iter()
            .find(|o| o.name == "selected")
            .expect("(selected) BoundEvent");
        let output_sym = ttc
            .get_symbol_of_node(selected_output.into(), &profile_cls)
            .expect("Symbol for (selected)");
        let Symbol::OutputBinding(output_binding) = output_sym else {
            panic!("Expected Symbol::OutputBinding, got: {output_sym:#?}");
        };
        assert!(matches!(
            &output_binding.bindings[0].target,
            BindingTargetSymbol::Directive(d) if d.r#ref.name == "BadgeComponent"
        ));

        // 6. `#hl="appHighlight"` -> `Symbol::Reference` targeting `HighlightDirective`
        let hl_ref = badge_el
            .references
            .iter()
            .find(|r| r.name == "hl")
            .expect("#hl Reference");
        let hl_sym = ttc
            .get_symbol_of_node(hl_ref.into(), &profile_cls)
            .expect("Symbol for #hl");
        let Symbol::Reference(hl_ref_sym) = hl_sym else {
            panic!("Expected Symbol::Reference, got: {hl_sym:#?}");
        };
        assert!(matches!(
            &hl_ref_sym.target,
            ReferenceSymbolTarget::Directive(sym_ref) if sym_ref.name == "HighlightDirective"
        ));
    }

    // ------------------------------------------------------------------------
    // Part B: Template Indexer (`get_indexed_components`)
    // ------------------------------------------------------------------------
    let indexed = compiler.get_indexed_components();
    assert_eq!(indexed.len(), 2);
    assert!(indexed.contains_key(&badge_cls.node));

    let profile_idx = indexed
        .get(&profile_cls.node)
        .expect("IndexedComponent for ProfileHeaderComponent");
    assert_eq!(profile_idx.name, "ProfileHeaderComponent");
    assert_eq!(profile_idx.selector.as_deref(), Some("app-profile-header"));
    assert_eq!(profile_idx.file_url, "/src/public_api.ts");
    assert!(profile_idx.errors.is_empty());

    let ids = &profile_idx.template.identifiers;
    assert!(
        ids.iter()
            .any(|id| id.kind() == IdentifierKind::LetDeclaration && id.name() == "formatted")
    );
    assert!(
        ids.iter()
            .any(|id| id.kind() == IdentifierKind::Property && id.name() == "username")
    );
    assert!(
        ids.iter()
            .any(|id| id.kind() == IdentifierKind::Property && id.name() == "badgeCount")
    );
    assert!(
        ids.iter()
            .any(|id| id.kind() == IdentifierKind::Property && id.name() == "onBadgeSelected")
    );
    assert!(ids.iter().any(|id| matches!(
        id,
        TopLevelIdentifier::Element(el)
            if el.name == "app-badge"
                && el.used_directives.iter().any(|d| d.node == badge_cls.node)
                && el.used_directives.iter().any(|d| d.node == dir_cls.node)
    )));
    assert!(ids.iter().any(|id| matches!(
        id,
        TopLevelIdentifier::BoundAttribute(attr)
            if attr.name == "label"
                && attr.kind == IdentifierKind::Input
                && attr.target == Some(TargetNode::new(badge_cls.node))
    )));
    assert!(ids.iter().any(|id| matches!(
        id,
        TopLevelIdentifier::BoundAttribute(attr)
            if attr.name == "appHighlight"
                && attr.kind == IdentifierKind::Input
                && attr.target == Some(TargetNode::new(dir_cls.node))
    )));
    assert!(ids.iter().any(|id| matches!(
        id,
        TopLevelIdentifier::BoundAttribute(attr)
            if attr.name == "selected"
                && attr.kind == IdentifierKind::Output
                && attr.target == Some(TargetNode::new(badge_cls.node))
    )));
    assert!(ids.iter().any(|id| matches!(
        id,
        TopLevelIdentifier::Pipe(pipe)
            if pipe.name == "handleTag" && pipe.target == Some(TargetNode::new(pipe_cls.node))
    )));
    assert!(
        ids.iter()
            .any(|id| id.kind() == IdentifierKind::Reference && id.name() == "badgeEl")
    );
    assert!(
        ids.iter()
            .any(|id| id.kind() == IdentifierKind::Reference && id.name() == "hl")
    );

    // ------------------------------------------------------------------------
    // Part C: API Docs Extractor (`extract_api_docs` & `DocEntry` JSON serialization)
    // ------------------------------------------------------------------------
    let docs = compiler.extract_api_docs("/src/public_api.ts");
    assert_eq!(docs.len(), 4);

    // 1. `@Pipe` (`HandleTagPipe`)
    let pipe_doc = docs
        .iter()
        .find(|e| e.name() == "HandleTagPipe")
        .expect("HandleTagPipe doc")
        .as_pipe()
        .expect("PipeEntry");
    assert_eq!(pipe_doc.pipe_name.as_deref(), Some("handleTag"));
    assert!(pipe_doc.is_standalone);
    assert!(pipe_doc.is_pure);
    assert_eq!(pipe_doc.usage, "{{ value_expression | handleTag }}");
    assert!(pipe_doc.jsdoc_tags.contains(&JsDocTagEntry {
        name: "publicApi".to_owned(),
        comment: String::new(),
    }));

    // 2. `@Directive` (`HighlightDirective`)
    let dir_entry = docs
        .iter()
        .find(|e| e.name() == "HighlightDirective")
        .expect("HighlightDirective doc");
    assert_eq!(dir_entry.entry_type(), EntryType::Directive);
    let dir_doc = dir_entry.as_directive().expect("DirectiveEntry");
    assert_eq!(dir_doc.selector, "[appHighlight]");
    assert_eq!(dir_doc.export_as, vec!["appHighlight"]);
    assert!(dir_doc.jsdoc_tags.contains(&JsDocTagEntry {
        name: "see".to_owned(),
        comment: "{@link BadgeComponent}".to_owned(),
    }));
    let accent_prop = dir_doc
        .members
        .iter()
        .find(|m| m.name() == "accentColor")
        .expect("accentColor member")
        .as_property()
        .expect("accentColor PropertyEntry");
    assert!(accent_prop.member_tags.contains(&MemberTags::Input));
    assert_eq!(accent_prop.input_alias.as_deref(), Some("appHighlight"));
    let highlighted_prop = dir_doc
        .members
        .iter()
        .find(|m| m.name() == "highlighted")
        .expect("highlighted member")
        .as_property()
        .expect("highlighted PropertyEntry");
    assert!(highlighted_prop.member_tags.contains(&MemberTags::Output));

    // 3. `@Component` (`BadgeComponent` & `ProfileHeaderComponent`)
    let badge_entry = docs
        .iter()
        .find(|e| e.name() == "BadgeComponent")
        .expect("BadgeComponent doc");
    assert_eq!(badge_entry.entry_type(), EntryType::Component);
    let badge_doc = badge_entry.as_directive().expect("BadgeComponent DirectiveEntry");
    let label_prop = badge_doc
        .members
        .iter()
        .find(|m| m.name() == "label")
        .expect("label member")
        .as_property()
        .expect("label PropertyEntry");
    assert!(label_prop.member_tags.contains(&MemberTags::Input));
    assert_eq!(label_prop.is_required_input, Some(true));
    let count_prop = badge_doc
        .members
        .iter()
        .find(|m| m.name() == "count")
        .expect("count signal input")
        .as_property()
        .expect("count PropertyEntry");
    assert!(count_prop.member_tags.contains(&MemberTags::Input));
    assert_eq!(count_prop.is_required_input, Some(false));
    let selected_prop = badge_doc
        .members
        .iter()
        .find(|m| m.name() == "selected")
        .expect("selected signal output")
        .as_property()
        .expect("selected PropertyEntry");
    assert!(selected_prop.member_tags.contains(&MemberTags::Output));

    let profile_entry = docs
        .iter()
        .find(|e| e.name() == "ProfileHeaderComponent")
        .expect("ProfileHeaderComponent doc");
    assert_eq!(profile_entry.entry_type(), EntryType::Component);
    assert!(profile_entry.jsdoc_tags().contains(&JsDocTagEntry {
        name: "deprecated".to_owned(),
        comment: "Prefer `ProfileCardV2Component` in new screens.".to_owned(),
    }));

    // 4. Verify `DocEntry` JSON output & round-trip deserialization
    let docs_json = serde_json::to_string_pretty(&docs).expect("serialize DocEntry JSON");
    assert!(docs_json.contains("\"entryType\": \"component\""));
    assert!(docs_json.contains("\"entryType\": \"directive\""));
    assert!(docs_json.contains("\"entryType\": \"pipe\""));
    assert!(docs_json.contains("\"jsdocTags\""));
    let round_tripped: Vec<DocEntry> =
        serde_json::from_str(&docs_json).expect("deserialize DocEntry JSON");
    assert_eq!(round_tripped, docs);

    // ------------------------------------------------------------------------
    // Part D: Shims (`ShimAdapter`, `ShimReferenceTagger`, `TypeCheckShimGenerator`)
    //         explicitly exercising `new_program` with Mandatory TSRS Safety Rule #1!
    // ------------------------------------------------------------------------
    let shim_fs: Arc<dyn FileSystem> = Arc::new(MockFileSystemPosix::new(true));
    set_file_system(Arc::clone(&shim_fs));
    shim_fs
        .ensure_dir(&AbsoluteFsPath::new_unchecked("/node_modules/@angular/core"))
        .unwrap();
    shim_fs
        .write_file_str(
            &AbsoluteFsPath::new_unchecked("/node_modules/@angular/core/index.d.ts"),
            DEFAULT_ANGULAR_CORE_DTS,
        )
        .unwrap();
    shim_fs
        .ensure_dir(&AbsoluteFsPath::new_unchecked("/src"))
        .unwrap();
    let app_abs = AbsoluteFsPath::new_unchecked("/src/app.ts");
    shim_fs
        .write_file_str(&app_abs, "export class AppRoot {}")
        .unwrap();

    // MANDATORY TSRS SAFETY RULE #1:
    // `no_lib: Tristate::True, single_threaded: Tristate::True` on `CompilerOptions`
    // AND `prog_opts.single_threaded = Tristate::True` on `ProgramOptions`!
    let ts_opts = CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        strict: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };
    let ngtsc_host = NgtscCompilerHost::new(Arc::clone(&shim_fs), ts_opts.clone());
    let vfs = vfstest::from_map(
        [
            ("/node_modules/@angular/core/index.d.ts", DEFAULT_ANGULAR_CORE_DTS),
            ("/src/app.ts", "export class AppRoot {}"),
        ],
        true,
    );
    let ts_fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));
    let ts_host = new_compiler_host("/", ts_fs, &bundled::default_lib_path(), None, None, None);
    let cmd = P::new(new_parsed_command_line(
        P::new(ts_opts),
        vec![app_abs.as_str().to_owned()],
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: true,
            current_directory: "/".to_owned(),
        },
    ));
    let mut prog_opts = ProgramOptions::new(cmd, ts_host);
    prog_opts.single_threaded = Tristate::True;
    let raw_program = new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled");

    let app_sf = raw_program
        .get_source_file("/src/app.ts")
        .expect("/src/app.ts");
    let mut shim_adapter = ShimAdapter::new(
        &ngtsc_host,
        std::slice::from_ref(&app_abs),
        Vec::new(),
        vec![Box::new(TypeCheckShimGenerator)],
        None,
    );
    let expected_shim_path = make_shim_file_name(&app_abs, ".ngtypecheck.ts");
    assert_eq!(
        expected_shim_path,
        TypeCheckShimGenerator::shim_for(&app_abs)
    );
    let generated_shim_sf = shim_adapter
        .maybe_generate(&expected_shim_path)
        .as_source_file()
        .expect("generated .ngtypecheck.ts shim SourceFile");
    assert!(is_shim(generated_shim_sf));
    assert!(is_file_shim_source_file(generated_shim_sf));
    assert!(shim_adapter.ignore_for_emit.contains(&generated_shim_sf));

    let mut ref_tagger = ShimReferenceTagger::new(["ngtypecheck"]);
    ref_tagger.tag(app_sf);
    assert_eq!(app_sf.referenced_files().len(), 1);
    assert_eq!(
        app_sf.referenced_files()[0].file_name,
        "/src/app.ngtypecheck.ts"
    );
    untag_ts_file(app_sf);
    assert!(app_sf.referenced_files().is_empty());
    retag_ts_file(app_sf);
    assert_eq!(app_sf.referenced_files().len(), 1);
}
