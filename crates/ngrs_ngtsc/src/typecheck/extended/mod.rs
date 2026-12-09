//! Angular Extended Template Diagnostics (`crates/ngrs_ngtsc/src/typecheck/extended/`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/index.ts`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/typecheck/extended/`

pub mod api;
pub mod checks;
pub mod extended_template_checker;

pub use api::{
    EXTENDED_ERROR_DETAILS_PAGE_BASE_URL, ErasedExtendedTemplateChecker, ExtendedTemplateChecker,
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error, is_access_from_unchecked_index,
};
pub use checks::{ALL_DIAGNOSTIC_FACTORIES, all_diagnostic_factories};
pub use extended_template_checker::ExtendedTemplateCheckerImpl;

use crate::diagnostics::ExtendedTemplateDiagnosticName;

/// Extended template diagnostic names retained for backwards-compatible configuration without
/// emitting `NG4005` (`ConfigExtendedDiagnosticsUnknownCheck`).
///
/// Mirrors `DEPRECATED_DIAGNOSTICS` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/index.ts`.
pub const DEPRECATED_DIAGNOSTICS: &[ExtendedTemplateDiagnosticName] = &[
    ExtendedTemplateDiagnosticName::UninvokedTrackFunction,
    ExtendedTemplateDiagnosticName::UninvokedFunctionInTextInterpolation,
    ExtendedTemplateDiagnosticName::NullishCoalescingNotNullable,
    ExtendedTemplateDiagnosticName::OptionalChainNotNullable,
];

/// All supported extended diagnostic names accepted in `angularCompilerOptions.extendedDiagnostics.checks`.
///
/// Mirrors `SUPPORTED_DIAGNOSTIC_NAMES` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/extended/index.ts`.
pub const SUPPORTED_DIAGNOSTIC_NAMES: &[ExtendedTemplateDiagnosticName] = &[
    ExtendedTemplateDiagnosticName::InvalidBananaInBox,
    ExtendedTemplateDiagnosticName::UnparenthesizedNullishCoalescing,
    ExtendedTemplateDiagnosticName::MissingControlFlowDirective,
    ExtendedTemplateDiagnosticName::MissingStructuralDirective,
    ExtendedTemplateDiagnosticName::TextAttributeNotBinding,
    ExtendedTemplateDiagnosticName::MissingNgForOfLet,
    ExtendedTemplateDiagnosticName::SuffixNotSupported,
    ExtendedTemplateDiagnosticName::InterpolatedSignalNotInvoked,
    ExtendedTemplateDiagnosticName::UninvokedFunctionInEventBinding,
    ExtendedTemplateDiagnosticName::UnusedLetDeclaration,
    ExtendedTemplateDiagnosticName::SkipHydrationNotStatic,
    ExtendedTemplateDiagnosticName::DeferTriggerMisconfiguration,
    ExtendedTemplateDiagnosticName::NumericCssPropertyRequiresUnit,
    ExtendedTemplateDiagnosticName::ControlFlowPreventingContentProjection,
    ExtendedTemplateDiagnosticName::UnusedStandaloneImports,
    ExtendedTemplateDiagnosticName::UninvokedTrackFunction,
    ExtendedTemplateDiagnosticName::UninvokedFunctionInTextInterpolation,
    ExtendedTemplateDiagnosticName::NullishCoalescingNotNullable,
    ExtendedTemplateDiagnosticName::OptionalChainNotNullable,
];

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    };

    use super::*;
    use crate::core::{
        DiagnosticCategoryLabel, ExtendedDiagnosticsChecks, ExtendedDiagnosticsConfig, NgCompiler,
        NgCompilerOptions,
    };
    use crate::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
    use crate::reflection::ClassDeclaration;

    fn strict_options() -> NgCompilerOptions {
        // MANDATORY TSRS SAFETY RULE #1: `no_lib: Tristate::True, single_threaded: Tristate::True`
        let ts_opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        });
        let mut opts = NgCompilerOptions::with_ts_options(ts_opts);
        opts.strict_templates = true;
        opts
    }

    #[test]
    fn format_extended_error_and_registry_match_angular_spec() {
        assert_eq!(all_diagnostic_factories().len(), 13);
        assert_eq!(
            format_extended_error(
                ErrorCode::InvalidBananaInBox,
                Some("In the two-way binding syntax")
            ),
            "In the two-way binding syntax. Find more at https://angular.dev/extended-diagnostics/NG8101"
        );
        assert_eq!(
            format_extended_error(ErrorCode::UnusedLetDeclaration, Some("Already punctuated.")),
            "Already punctuated. Find more at https://angular.dev/extended-diagnostics/NG8112"
        );
        assert_eq!(
            format_extended_error(ErrorCode::SuffixNotSupported, None),
            "Find more at https://angular.dev/extended-diagnostics/NG8106"
        );
    }

    #[test]
    fn all_13_extended_template_checks_emit_expected_diagnostics() {
        let files = &[
            (
                "/src/checks.component.ts",
                r#"
                import { Component, signal } from '@angular/core';

                @Component({
                    selector: 'app-all-checks',
                    template: `
                        <input ([ngModel])="name" />
                        <p>{{ a && b ?? c }}</p>
                        <div *ngIf="ready">ctrl</div>
                        <div style.color="red" attr.role="button">attr</div>
                        <li *ngFor="items">item</li>
                        <div [attr.width.px]="10">suffix</div>
                        <span>{{ countSig }}</span>
                        <button (click)="() => onSave()">Save</button>
                        @let unusedLet = 42;
                        <section [ngSkipHydration]="true">hyd</section>
                        @defer (on immediate; prefetch on timer(100ms)) {
                            <b>deferred</b>
                        }
                        <p *customFlag="ready">flag</p>
                        <div [style.width]="100" [style.marginTop]="-12" [style.width]="0">box</div>
                    `,
                })
                export class AllChecksComponent {
                    name = 'init';
                    a = true;
                    b: string | null = null;
                    c = 'fallback';
                    ready = true;
                    items = [1, 2, 3];
                    countSig = signal(7);
                    onSave(): void {}
                }
                "#,
            ),
        ];

        let opts = strict_options();
        let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, opts.clone());
        let sf = compiler
            .program()
            .get_source_file("/src/checks.component.ts")
            .expect("checks.component.ts");
        let cls = sf
            .statements()
            .nodes()
            .iter()
            .find_map(|&s| ClassDeclaration::try_from_node(s))
            .expect("AllChecksComponent");

        let ttc = compiler.get_template_type_checker();
        let mut ext_checker = ExtendedTemplateCheckerImpl::new(ttc, &opts);
        assert_eq!(ext_checker.active_check_count(), 13);

        let diags = ext_checker.get_diagnostics_for_component(&cls);
        let codes: Vec<i32> = diags.iter().map(|d| d.code).collect();

        let expected_error_codes = [
            ErrorCode::InvalidBananaInBox,               // NG8101
            ErrorCode::UnparenthesizedNullishCoalescing, // NG8114
            ErrorCode::MissingControlFlowDirective,      // NG8103
            ErrorCode::TextAttributeNotBinding,          // NG8104
            ErrorCode::MissingNgForOfLet,                // NG8105
            ErrorCode::SuffixNotSupported,               // NG8106
            ErrorCode::InterpolatedSignalNotInvoked,     // NG8109
            ErrorCode::UninvokedFunctionInEventBinding,  // NG8111
            ErrorCode::UnusedLetDeclaration,             // NG8112
            ErrorCode::SkipHydrationNotStatic,           // NG8108
            ErrorCode::DeferTriggerMisconfiguration,     // NG8021
            ErrorCode::MissingStructuralDirective,       // NG8116
            ErrorCode::NumericCssPropertyRequiresUnit,   // NG8119
        ];

        for expected in expected_error_codes {
            assert!(
                codes.contains(&ng_error_code(expected)),
                "Missing expected extended diagnostic {expected:?} (NG{}), got codes: {codes:?}\ndiags: {diags:#?}",
                expected.code()
            );
        }

        // Default category is Warning for all extended checks
        for d in &diags {
            assert_eq!(d.category, NgDiagnosticCategory::Warning);
        }

        // Verify `[style.width]="0"` did NOT trigger NG8119 (only `100` and `-12` did = 2 diagnostics)
        let ng8119_count = diags
            .iter()
            .filter(|d| d.code == ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit))
            .count();
        assert_eq!(ng8119_count, 2);
    }

    #[test]
    fn extended_diagnostics_config_honors_error_warning_and_suppress_categories() {
        let files = &[
            (
                "/src/cfg.component.ts",
                r#"
                import { Component } from '@angular/core';

                @Component({
                    selector: 'app-cfg',
                    template: `
                        @let neverRead = 1;
                        <div [attr.height.px]="20" [style.height]="50"></div>
                    `,
                })
                export class CfgComponent {}
                "#,
            ),
        ];

        let mut opts = strict_options();
        opts.extended_diagnostics = Some(ExtendedDiagnosticsConfig {
            default_category: DiagnosticCategoryLabel::Error,
            checks: ExtendedDiagnosticsChecks {
                unused_let_declaration: Some(DiagnosticCategoryLabel::Suppress),
                suffix_not_supported: Some(DiagnosticCategoryLabel::Warning),
                ..ExtendedDiagnosticsChecks::default()
            },
        });

        let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, opts);
        let diags = compiler.get_diagnostics();

        // `unusedLetDeclaration` was suppressed!
        assert!(
            !diags
                .iter()
                .any(|d| d.code == ng_error_code(ErrorCode::UnusedLetDeclaration)),
            "Expected NG8112 to be suppressed, got: {diags:#?}"
        );

        // `suffixNotSupported` was overridden to Warning!
        let suffix_diag = diags
            .iter()
            .find(|d| d.code == ng_error_code(ErrorCode::SuffixNotSupported))
            .expect("Expected NG8106 SuffixNotSupported");
        assert_eq!(suffix_diag.category, NgDiagnosticCategory::Warning);

        // `numericCssPropertyRequiresUnit` inherited `default_category: Error`!
        let unit_diag = diags
            .iter()
            .find(|d| d.code == ng_error_code(ErrorCode::NumericCssPropertyRequiresUnit))
            .expect("Expected NG8119 NumericCssPropertyRequiresUnit");
        assert_eq!(unit_diag.category, NgDiagnosticCategory::Error);
    }

    #[test]
    fn ng19_optional_chain_and_nullish_coalescing_not_nullable_and_hmr_unused_imports() {
        let files = &[
            (
                "/src/ng19.component.ts",
                r#"
                import { Component } from '@angular/core';

                @Component({
                    selector: 'used-child',
                    standalone: true,
                    template: '<span>used</span>',
                })
                export class UsedChild {}

                @Component({
                    selector: 'unused-child',
                    standalone: true,
                    template: '<span>child</span>',
                })
                export class UnusedChild {}

                @Component({
                    selector: 'app-ng19',
                    standalone: true,
                    imports: [UsedChild, UnusedChild],
                    template: `
                        <used-child></used-child>
                        <div>{{ nonNullObj?.id }}</div>
                        <div>{{ nonNullMap?.[key] }}</div>
                        <div>{{ nullableObj?.id }}</div>
                        <div>{{ nonNullText ?? 'fallback' }}</div>
                    `,
                })
                export class Ng19Component {
                    nonNullObj!: { id: string };
                    nonNullMap: { [k: string]: string } = {};
                    key: string = 'a';
                    nullableObj: { id: string } | null = null;
                    nonNullText: string = 'ok';
                }
                "#,
            ),
        ];

        let mut opts = strict_options();
        opts.angular_core_version = Some("19.2.0".to_owned());
        opts.enable_hmr = true;

        let (mut compiler, _fs) = NgCompiler::from_files_in_memory(files, opts);
        let diags = compiler.get_diagnostics();

        let unused_diags: Vec<_> = diags
            .iter()
            .filter(|d| d.code == ng_error_code(ErrorCode::UnusedStandaloneImports))
            .collect();
        assert_eq!(
            unused_diags.len(),
            1,
            "Expected NG8113 even with enable_hmr=true, got: {diags:#?}"
        );
        assert!(unused_diags[0].flatten_message().contains("UnusedChild"));

        let opt_chain_diags: Vec<_> = diags
            .iter()
            .filter(|d| d.code == ng_error_code(ErrorCode::OptionalChainNotNullable))
            .collect();
        assert_eq!(
            opt_chain_diags.len(),
            2,
            "Expected 2 NG8107 warnings (nonNullObj?.id and nonNullMap?.[key], NOT nullableObj?.id), got: {diags:#?}"
        );
        assert!(
            opt_chain_diags[0]
                .flatten_message()
                .contains("can be replaced with the '.' operator")
        );
        assert!(
            opt_chain_diags[1]
                .flatten_message()
                .contains("can be safely removed")
        );

        let nullish_diags: Vec<_> = diags
            .iter()
            .filter(|d| d.code == ng_error_code(ErrorCode::NullishCoalescingNotNullable))
            .collect();
        assert_eq!(
            nullish_diags.len(),
            1,
            "Expected 1 NG8102 warning on nonNullText ?? 'fallback', got: {diags:#?}"
        );
    }
}
