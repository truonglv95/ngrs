//! 1:1 port of
//! `_submodules/angular/packages/compiler-cli/linker/test/file_linker/needs_linking_spec.ts`.

use ngrs_ngtsc::linker::needs_linking;

#[test]
fn should_return_true_for_directive_declarations() {
    assert!(needs_linking(
        "file.js",
        r"
      export class Dir {
        ɵdir = ɵɵngDeclareDirective({type: Dir});
      }
    ",
    ));
}

#[test]
fn should_return_true_for_namespaced_directive_declarations() {
    assert!(needs_linking(
        "file.js",
        r"
      export class Dir {
        ɵdir = ng.ɵɵngDeclareDirective({type: Dir});
      }
    ",
    ));
}

#[test]
fn should_return_true_for_unrelated_usages_of_ng_declare_directive() {
    assert!(needs_linking(
        "file.js",
        r"
      const fnName = 'ɵɵngDeclareDirective';
    ",
    ));
}

#[test]
fn should_return_false_when_the_file_does_not_contain_ng_declare_directive() {
    assert!(!needs_linking(
        "file.js",
        r"
      const foo = ngDeclareDirective;
    ",
    ));
}

#[test]
fn should_return_true_for_component_declarations() {
    assert!(needs_linking(
        "file.js",
        r"
      export class Cmp {
        ɵdir = ɵɵngDeclareComponent({type: Cmp});
      }
    ",
    ));
}

#[test]
fn should_return_true_for_namespaced_component_declarations() {
    assert!(needs_linking(
        "file.js",
        r"
      export class Cmp {
        ɵdir = ng.ɵɵngDeclareComponent({type: Cmp});
      }
    ",
    ));
}

#[test]
fn should_return_true_for_unrelated_usages_of_ng_declare_component() {
    assert!(needs_linking(
        "file.js",
        r"
      const fnName = 'ɵɵngDeclareComponent';
    ",
    ));
}

#[test]
fn should_return_false_when_the_file_does_not_contain_ng_declare_component() {
    assert!(!needs_linking(
        "file.js",
        r"
      const foo = ngDeclareComponent;
    ",
    ));
}
