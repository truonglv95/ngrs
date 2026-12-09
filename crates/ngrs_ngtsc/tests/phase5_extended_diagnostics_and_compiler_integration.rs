//! Phase 5 End-to-End Integration Tests:
//! - All 13 Extended Template Diagnostics wired into `NgCompiler::get_diagnostics()` and
//!   `NgCompiler::get_diagnostics_for_file(...)`
//! - `NgCompiler::get_template_type_checker()` symbol, type, completion, and TCB inspection
//! - `NgCompiler::get_indexed_components()` (`Indexer` integration)
//! - `NgCompiler::extract_api_docs(...)` (`DocsExtractor` integration)
//! - `ngrs_ngtsc::shims` (`ShimAdapter`, `ShimReferenceTagger`, `TypeCheckShimGenerator`)

use ngrs_ngtsc::core::{
    DiagnosticCategoryLabel, ExtendedDiagnosticsChecks, ExtendedDiagnosticsConfig, NgCompiler,
    NgCompilerOptions,
};
use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
use ngrs_ngtsc::docs::EntryType;
use ngrs_ngtsc::file_system::AbsoluteFsPath;
use ngrs_ngtsc::indexer::IdentifierKind;
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::shims::make_shim_file_name;
use ngrs_ngtsc::typecheck::{OptimizeFor, TypeCheckShimGenerator};
use pretty_assertions::assert_eq;
use tsrs_core::{CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate};

fn make_strict_options() -> NgCompilerOptions {
    // MANDATORY TSRS SAFETY RULE #1:
    // Always set `no_lib: Tristate::True, single_threaded: Tristate::True` on `CompilerOptions`!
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

#[test]
fn ng_compiler_surfaces_template_type_errors_and_extended_diagnostics_end_to_end() {
    let mut opts = make_strict_options();
    opts.extended_diagnostics = Some(ExtendedDiagnosticsConfig {
        default_category: DiagnosticCategoryLabel::Warning,
        checks: ExtendedDiagnosticsChecks {
            interpolated_signal_not_invoked: Some(DiagnosticCategoryLabel::Error),
            uninvoked_function_in_event_binding: Some(DiagnosticCategoryLabel::Error),
            defer_trigger_misconfiguration: Some(DiagnosticCategoryLabel::Warning),
            ..ExtendedDiagnosticsChecks::default()
        },
    });

    let files = &[
        (
            "/src/child.component.ts",
            r"
            import { Component, input } from '@angular/core';

            @Component({
                selector: 'app-counter-badge',
                template: '<b>{{ count() }}</b>',
            })
            export class CounterBadgeComponent {
                count = input.required<number>();
            }
            ",
        ),
        (
            "/src/dashboard.component.html",
            r#"
            <app-counter-badge [count]="wrongType" />
            <p>{{ titleSig }}</p>
            <button (click)="() => save()">Save</button>
            @let unusedLocal = 99;
            @defer (on timer(100ms); prefetch on timer(250ms)) {
                <div [style.padding]="16">Deferred body</div>
            }
            "#,
        ),
        (
            "/src/dashboard.component.ts",
            r"
            import { Component, signal } from '@angular/core';
            import { CounterBadgeComponent } from './child.component';

            @Component({
                selector: 'app-dashboard',
                imports: [CounterBadgeComponent],
                templateUrl: './dashboard.component.html',
            })
            export class DashboardComponent {
                wrongType = 'not-a-number';
                titleSig = signal('Overview');
                save(): void {}
            }
            ",
        ),
    ];

    let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, opts);

    // Clean child file has 0 diagnostics!
    let child_diags = compiler.get_diagnostics_for_file("/src/child.component.ts");
    assert!(
        child_diags.is_empty(),
        "Expected 0 diagnostics in child.component.ts, got: {child_diags:#?}"
    );

    // Dashboard file has both TCB TS2322 type mismatch AND extended template diagnostics!
    let dash_diags = compiler.get_diagnostics_for_file("/src/dashboard.component.ts");
    let all_diags = compiler.get_diagnostics();
    assert_eq!(dash_diags.len(), all_diags.len());

    let codes: Vec<i32> = all_diags.iter().map(|d| d.code).collect();

    // 1. TCB type-checking error TS2322 on `[count]="wrongType"` (`string` not assignable to `number`)
    assert!(
        codes.contains(&2322),
        "Expected TS2322 from TemplateTypeChecker on [count]=\"wrongType\", got: {all_diags:#?}"
    );

    // 2. NG8109 (`InterpolatedSignalNotInvoked`) upgraded to `Error`!
    let sig_diag = all_diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::InterpolatedSignalNotInvoked))
        .expect("Expected NG8109 InterpolatedSignalNotInvoked");
    assert_eq!(sig_diag.category, NgDiagnosticCategory::Error);
    assert!(sig_diag.flatten_message().contains("titleSig()"));

    // 3. NG8111 (`UninvokedFunctionInEventBinding`) upgraded to `Error`!
    let evt_diag = all_diags
        .iter()
        .find(|d| d.code == ng_error_code(ErrorCode::UninvokedFunctionInEventBinding))
        .expect("Expected NG8111 UninvokedFunctionInEventBinding");
    assert_eq!(evt_diag.category, NgDiagnosticCategory::Error);
    assert!(evt_diag.flatten_message().contains("Arrow function will not be invoked"));

    // 4. NG8112 (`UnusedLetDeclaration`), NG8021 (`DeferTriggerMisconfiguration`), NG8119 (`NumericCssPropertyRequiresUnit`)
    assert!(codes.contains(&ng_error_code(ErrorCode::UnusedLetDeclaration)));
    assert!(codes.contains(&ng_error_code(ErrorCode::DeferTriggerMisconfiguration)));
    assert!(codes.contains(&ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit)));
}

#[test]
fn ng_compiler_integrates_template_type_checker_indexer_docs_extractor_and_shims() {
    let files = &[
        (
            "/src/public_api.ts",
            r#"
            import { Component, Directive, Pipe, PipeTransform, input, output } from '@angular/core';

            /** Formats currency values. */
            @Pipe({ name: 'money' })
            export class MoneyPipe implements PipeTransform {
                transform(amount: number): string {
                    return '$' + amount;
                }
            }

            /** Highlights positive balances. */
            @Directive({ selector: '[appPositive]' })
            export class PositiveDirective {
                appPositive = input(true);
            }

            /** Displays an account summary card. */
            @Component({
                selector: 'app-account-card',
                imports: [MoneyPipe, PositiveDirective],
                template: `
                    @let bonus = 10;
                    <section #cardEl [appPositive]="balance() > 0">
                        <h3>{{ owner }}</h3>
                        <span>{{ (balance() + bonus) | money }}</span>
                    </section>
                `,
            })
            export class AccountCardComponent {
                /** Account owner display name. */
                owner = 'Ada';
                /** Current account balance signal. */
                balance = input(100);
                /** Fired when card is selected. */
                selected = output<string>();
            }
            "#,
        ),
    ];

    let opts = make_strict_options();
    let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, opts);

    // 1. Clean project produces 0 diagnostics!
    let diags = compiler.get_diagnostics();
    assert!(
        diags.is_empty(),
        "Expected 0 diagnostics on valid AccountCardComponent, got: {diags:#?}"
    );

    // 2. `get_template_type_checker()` exposes parsed templates and generated `.ngtypecheck.ts` TCBs!
    let sf = compiler
        .program()
        .get_source_file("/src/public_api.ts")
        .expect("public_api.ts");
    let account_cls = sf
        .statements()
        .nodes()
        .iter()
        .copied()
        .filter_map(ClassDeclaration::try_from_node)
        .find(|c| c.name == "AccountCardComponent")
        .expect("AccountCardComponent");

    {
        let ttc = compiler.get_template_type_checker();
        let tpl = ttc
            .get_template(&account_cls, OptimizeFor::SingleFile)
            .expect("template AST");
        assert!(!tpl.is_empty());
        assert!(ttc.get_type_check_block(&account_cls).is_some());

        let expected_shim =
            TypeCheckShimGenerator::shim_for(&AbsoluteFsPath::new_unchecked("/src/public_api.ts"));
        assert_eq!(
            expected_shim.as_str(),
            make_shim_file_name(
                &AbsoluteFsPath::new_unchecked("/src/public_api.ts"),
                ".ngtypecheck.ts"
            )
            .as_str()
        );
        assert!(ttc.is_tracked_type_check_file(&expected_shim));
    }

    // 3. `get_indexed_components()` indexes `AccountCardComponent` template identifiers!
    let indexed = compiler.get_indexed_components();
    assert_eq!(indexed.len(), 1);
    let indexed_card = indexed
        .get(&account_cls.node)
        .expect("IndexedComponent for AccountCardComponent");
    assert_eq!(indexed_card.name, "AccountCardComponent");
    assert_eq!(indexed_card.selector.as_deref(), Some("app-account-card"));
    assert!(
        indexed_card
            .template
            .identifiers
            .iter()
            .any(|id| id.kind() == IdentifierKind::Element && id.name() == "section"),
        "identifiers: {:#?}",
        indexed_card.template.identifiers
    );
    assert!(
        indexed_card
            .template
            .identifiers
            .iter()
            .any(|id| id.kind() == IdentifierKind::LetDeclaration && id.name() == "bonus"),
        "identifiers: {:#?}",
        indexed_card.template.identifiers
    );
    assert!(indexed_card.template.file_url.contains("public_api.ts"));

    // 4. `extract_api_docs(...)` extracts public API documentation entries from `/src/public_api.ts`!
    let docs = compiler.extract_api_docs("/src/public_api.ts");
    assert_eq!(docs.len(), 3);
    assert!(
        docs.iter()
            .any(|e| e.name() == "MoneyPipe" && e.entry_type() == EntryType::Pipe)
    );
    assert!(
        docs.iter()
            .any(|e| e.name() == "PositiveDirective" && e.entry_type() == EntryType::Directive)
    );
    let card_doc = docs
        .iter()
        .find(|e| e.name() == "AccountCardComponent")
        .expect("AccountCardComponent doc entry");
    assert_eq!(card_doc.entry_type(), EntryType::Component);
    assert_eq!(card_doc.description(), "Displays an account summary card.");
}
