//! 1:1 Conformance test suite ported from `@angular/compiler/test/i18n/*_spec.ts`
//! and `@angular/compiler/test/i18n/serializers/*_spec.ts`.

mod conformance_i18n {
    pub mod digest_spec;
    pub mod extractor_merger_spec;
    pub mod i18n_ast_spec;
    pub mod i18n_html_parser_spec;
    pub mod i18n_parser_spec;
    pub mod integration_common;
    pub mod integration_xliff2_spec;
    pub mod integration_xliff_spec;
    pub mod integration_xmb_xtb_spec;
    pub mod message_bundle_spec;
    pub mod serializers;
    pub mod translation_bundle_spec;
    pub mod whitespace_sensitivity_spec;
}
