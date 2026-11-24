// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/test_case_helper.ts`.
#![allow(dead_code)]

use indexmap::IndexMap;
use ngrs_compiler::typecheck::api::TypeCheckingConfig;
use tsrs_core::{CompilerOptions, Tristate};

use crate::test_support::{
    TestDeclaration, TestDirective, TestInputSpec, diagnose,
};

#[derive(Debug, Clone)]
pub struct TestInput {
    pub r#type: &'static str,
    pub is_signal: bool,
    pub restriction_modifier: Option<&'static str>,
}

impl TestInput {
    pub const fn new(r#type: &'static str, is_signal: bool) -> Self {
        Self {
            r#type,
            is_signal,
            restriction_modifier: None,
        }
    }

    pub const fn restricted(
        r#type: &'static str,
        is_signal: bool,
        modifier: &'static str,
    ) -> Self {
        Self {
            r#type,
            is_signal,
            restriction_modifier: Some(modifier),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TestOutput {
    pub r#type: &'static str,
    pub restriction_modifier: Option<&'static str>,
}

impl TestOutput {
    pub const fn new(r#type: &'static str) -> Self {
        Self {
            r#type,
            restriction_modifier: None,
        }
    }

    pub const fn restricted(r#type: &'static str, modifier: &'static str) -> Self {
        Self {
            r#type,
            restriction_modifier: Some(modifier),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ExpectedDiagnostic {
    Exact(&'static str),
    Contains(&'static str),
}

pub struct TestCase {
    pub id: &'static str,
    pub inputs: Vec<(&'static str, TestInput)>,
    pub outputs: Vec<(&'static str, TestOutput)>,
    pub template: &'static str,
    pub extra_directive_members: Vec<&'static str>,
    pub directive_generics: Option<&'static str>,
    pub extra_file_content: Option<&'static str>,
    pub component: Option<&'static str>,
    pub expected: Vec<ExpectedDiagnostic>,
    pub options: Option<TypeCheckingConfig>,
}

impl TestCase {
    pub fn new(id: &'static str, template: &'static str) -> Self {
        Self {
            id,
            inputs: Vec::new(),
            outputs: Vec::new(),
            template,
            extra_directive_members: Vec::new(),
            directive_generics: None,
            extra_file_content: None,
            component: None,
            expected: Vec::new(),
            options: None,
        }
    }
}

pub fn type_check_diagnose(c: &TestCase, strict: bool) {
    let input_fields: Vec<String> = c
        .inputs
        .iter()
        .map(|(name, inp)| {
            format!(
                "{} {name}: {};",
                inp.restriction_modifier.unwrap_or(""),
                inp.r#type
            )
        })
        .collect();

    let output_fields: Vec<String> = c
        .outputs
        .iter()
        .map(|(name, out)| {
            format!(
                "{} {name}: {};",
                out.restriction_modifier.unwrap_or(""),
                out.r#type
            )
        })
        .collect();

    let test_component = format!(
        r"
      import {{
        InputSignal,
        EventEmitter,
        OutputEmitterRef,
        InputSignalWithTransform,
        ModelSignal,
        WritableSignal,
      }} from '@angular/core';

      {}

      class Dir{} {{
        {}
        {}

        {}
      }}
      class TestComponent {{
        {}
      }}
    ",
        c.extra_file_content.unwrap_or(""),
        c.directive_generics.unwrap_or(""),
        input_fields.join("\n"),
        output_fields.join("\n"),
        c.extra_directive_members.join("\n"),
        c.component.unwrap_or(""),
    );

    let mut dir = TestDirective::new("Dir", Some("[dir]"))
        .export_as(vec!["dir"])
        .generic(c.directive_generics.is_some());

    let mut input_map = IndexMap::new();
    let mut restricted_fields = Vec::new();
    for (name, inp) in &c.inputs {
        input_map.insert(
            (*name).to_owned(),
            TestInputSpec::Full {
                class_property_name: (*name).to_owned(),
                binding_property_name: (*name).to_owned(),
                required: false,
                is_signal: inp.is_signal,
                transform: None,
            },
        );
        if inp.restriction_modifier.is_some() {
            restricted_fields.push((*name).to_owned());
        }
    }
    dir.inputs = input_map;
    dir.restricted_input_fields = restricted_fields;

    for (name, _) in &c.outputs {
        dir.outputs.insert((*name).to_owned(), (*name).to_owned());
    }

    let compiler_options = strict.then(|| CompilerOptions {
        strict: Tristate::True,
        ..CompilerOptions::default()
    });

    let messages = diagnose(
        c.template,
        &test_component,
        Some(vec![TestDeclaration::Directive(dir)]),
        Vec::new(),
        c.options.clone(),
        compiler_options,
    );

    assert_eq!(
        messages.len(),
        c.expected.len(),
        "case `{}` (strict={strict}): expected {} diagnostics {:?}, got {:?}",
        c.id,
        c.expected.len(),
        c.expected,
        messages
    );
    for (actual, exp) in messages.iter().zip(&c.expected) {
        match exp {
            ExpectedDiagnostic::Exact(s) => {
                pretty_assertions::assert_eq!(actual, s, "case `{}` (strict={strict})", c.id);
            }
            ExpectedDiagnostic::Contains(sub) => {
                assert!(
                    actual.contains(sub),
                    "case `{}` (strict={strict}): expected `{actual}` to contain `{sub}`",
                    c.id
                );
            }
        }
    }
}
