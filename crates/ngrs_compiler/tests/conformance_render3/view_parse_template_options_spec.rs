//! 1:1 port of `@angular/compiler/test/render3/view/parse_template_options_spec.ts`.

use pretty_assertions::assert_eq;

use ngrs_compiler::{ParseTemplateOptions, parse_template};

#[test]
fn should_include_an_array_of_html_comment_nodes_on_the_returned_r3_ast() {
    let html = "
      <!-- eslint-disable-next-line -->
      <div *ngFor=\"let item of items\">
        {{item.name}}
      </div>

      <div>
        <p>
          <!-- some nested comment -->
          <span>Text</span>
        </p>
        <div
        // some comment in the middle of an element
        /*some other comment*/
        /* some other comment with trailing space */
        ></div>
      </div>
    ";

    let template_no_comments_option = parse_template(html, "", ParseTemplateOptions::default());
    assert!(template_no_comments_option.comment_nodes.is_none());

    let template_comments_option_disabled = parse_template(
        html,
        "",
        ParseTemplateOptions {
            collect_comment_nodes: Some(false),
            ..ParseTemplateOptions::default()
        },
    );
    assert!(template_comments_option_disabled.comment_nodes.is_none());

    let template_comments_option_enabled = parse_template(
        html,
        "",
        ParseTemplateOptions {
            collect_comment_nodes: Some(true),
            ..ParseTemplateOptions::default()
        },
    );
    let comments = template_comments_option_enabled
        .comment_nodes
        .expect("expected comment_nodes to be Some");
    assert_eq!(comments.len(), 5);

    assert_eq!(comments[0].value, "eslint-disable-next-line");
    assert_eq!(
        comments[0].source_span.to_string(),
        "<!-- eslint-disable-next-line -->"
    );

    assert_eq!(comments[1].value, "some nested comment");
    assert_eq!(
        comments[1].source_span.to_string(),
        "<!-- some nested comment -->"
    );

    assert_eq!(
        comments[2].value,
        " some comment in the middle of an element"
    );
    assert_eq!(
        comments[2].source_span.to_string(),
        "// some comment in the middle of an element"
    );

    assert_eq!(comments[3].value, "some other comment");
    assert_eq!(
        comments[3].source_span.to_string(),
        "/*some other comment*/"
    );

    // Trailing space behavior
    assert_eq!(
        comments[4].value,
        " some other comment with trailing space "
    );
    assert_eq!(
        comments[4].source_span.to_string(),
        "/* some other comment with trailing space */"
    );
}
