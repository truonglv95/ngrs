//! Port of `_submodules/angular/packages/compiler/test/i18n/whitespace_sensitivity_spec.ts`.

use std::collections::HashMap;

use ngrs_compiler::i18n::{self, MessageBundle, Serializer, Visitor, Xmb};
use ngrs_compiler::ml_parser::html_parser::HtmlParser;

#[derive(Debug, Clone, PartialEq, Eq)]
struct AssertableMessage {
    id: String,
    text: String,
}

struct DebugSerializer;

impl Visitor<()> for DebugSerializer {
    type Result = String;

    fn visit_text(&mut self, text: &i18n::Text, (): ()) -> String {
        text.value.clone()
    }

    fn visit_container(&mut self, container: &i18n::Container, (): ()) -> String {
        let inner: Vec<String> = container
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect();
        format!("[{}]", inner.join(", "))
    }

    fn visit_icu(&mut self, icu: &i18n::Icu, (): ()) -> String {
        let str_cases: Vec<String> = icu
            .cases
            .iter()
            .map(|(k, v)| format!("{k} {{{}}}", v.visit(self, ())))
            .collect();
        format!("{{{}, {}, {}}}", icu.expression, icu.r#type, str_cases.join(", "))
    }

    fn visit_tag_placeholder(&mut self, ph: &i18n::TagPlaceholder, (): ()) -> String {
        if ph.is_void {
            format!(r#"<ph tag name="{}"/>"#, ph.start_name)
        } else {
            let children: Vec<String> = ph
                .children
                .iter()
                .map(|child| child.visit(self, ()))
                .collect();
            format!(
                r#"<ph tag name="{}">{}</ph name="{}">"#,
                ph.start_name,
                children.join(", "),
                ph.close_name
            )
        }
    }

    fn visit_placeholder(&mut self, ph: &i18n::Placeholder, (): ()) -> String {
        format!(r#"<ph name="{}"/>"#, ph.name)
    }

    fn visit_icu_placeholder(&mut self, ph: &i18n::IcuPlaceholder, (): ()) -> String {
        format!(r#"<ph icu name="{}"/>"#, ph.name)
    }

    fn visit_block_placeholder(&mut self, ph: &i18n::BlockPlaceholder, (): ()) -> String {
        let children: Vec<String> = ph
            .children
            .iter()
            .map(|child| child.visit(self, ()))
            .collect();
        format!(
            r#"<ph block name="{}">{}</ph name="{}">"#,
            ph.start_name,
            children.join(", "),
            ph.close_name
        )
    }
}

fn extract_messages_ws(source: &str, preserve_whitespace: bool) -> Vec<AssertableMessage> {
    let mut bundle = MessageBundle::new(
        HtmlParser::new(),
        Vec::new(),
        HashMap::new(),
        None,
        preserve_whitespace,
    );
    let errors = bundle.update_from_template(source, "url");
    assert!(
        errors.is_empty(),
        "Failed to parse template:\n{}",
        errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n\n")
    );

    let xmb_serializer = Xmb::new();
    let mut debug_serializer = DebugSerializer;
    bundle
        .get_messages()
        .iter()
        .map(|message| AssertableMessage {
            id: xmb_serializer.digest(message),
            text: message
                .nodes
                .iter()
                .map(|node| node.visit(&mut debug_serializer, ()))
                .collect::<String>(),
        })
        .collect()
}

mod ignores_whitespace_changes_when_disabled {
    use super::*;

    const ONE_LINE_INITIAL: &str = r#"<div i18n>Hello, World!</div>
<div i18n>Hello {{ abc }}</div>
<div i18n>Start {{ abc }} End</div>
<div i18n>{{ first }} middle {{ end }}</div>
<div i18n><a href="/foo">First Second</a></div>
<div i18n>Before <a href="/foo">First Second</a> After</div>
<div i18n><input type="text" /></div>
<div i18n>Before <input type="text" /> After</div>
<div i18n>{apples, plural, =1 {One apple.} =other {Many apples.}}</div>
<div i18n>{apples, plural, =other {{bananas, plural, =other{Many apples and bananas.}}}}</div>

i18nPreserveWhitespaceForLegacyExtraction does not support changing ICU case text.
Test case is disabled by omitting the i18n attribute.
<div>{apples, plural, =1 {One apple.} =other {Many apples.}}</div>"#;

    const MULTI_LINE_BLOCK: &str = r#"<div i18n>
  Hello, World!
</div>
<div i18n>
  Hello {{ abc }}
</div>
<div i18n>
  Start {{ abc }} End
</div>
<div i18n>
  {{ first }} middle {{ end }}
</div>
<div i18n>
  <a href="/foo">
    First
    Second
  </a>
</div>
<div i18n>
  Before
  <a href="/foo">
    First
    Second
  </a>
  After
</div>
<div i18n>
  <input type="text" />
</div>
<div i18n>
  Before
  <input type="text" />
  After
</div>
<div i18n>{
  apples, plural,
  =1 {One apple.}
  =other {Many apples.}
}</div>
<div i18n>{
  apples, plural,
  =other {{bananas, plural,
    =other{Many apples and bananas.}
  }}
}</div>

i18nPreserveWhitespaceForLegacyExtraction does not support changing ICU case text.
Test case is disabled by omitting the i18n attribute.
<div>{
  apples, plural,
  =1 {
    One
    apple.
  }
  =other {
    Many
    apples.
  }
}</div>"#;

    #[test]
    fn from_converting_one_line_messages_to_block_messages() {
        let initial = extract_messages_ws(ONE_LINE_INITIAL, false);
        let multi_line = extract_messages_ws(MULTI_LINE_BLOCK, false);

        assert_eq!(multi_line.len(), 10);
        let multi_ids: Vec<&str> = multi_line.iter().map(|m| m.id.as_str()).collect();
        let init_ids: Vec<&str> = initial.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(multi_ids, init_ids);
    }

    const UNINDENTED_SRC: &str = r#"<div i18n>
  Hello, World!
</div>
<div i18n>
  Hello {{ abc }}
</div>
<div i18n>
  Start {{ abc }} End
</div>
<div i18n>
  {{ first }} middle {{ end }}
</div>
<div i18n>
  <a href="/foo">
    Foo
  </a>
</div>
<div i18n>
  Before
  <a href="/foo">Link</a>
  After
</div>
<div i18n>
  <input type="text" />
</div>
<div i18n>
  Before <input type="text" /> After
</div>
<div i18n>{
  apples, plural,
  =1 {One apple.}
  =other {Many apples.}
}</div>
<div i18n>{
  apples, plural,
  =other {{bananas, plural,
    =other{Many apples and bananas.}
  }}
}</div>

i18nPreserveWhitespaceForLegacyExtraction does not support indenting ICU case text.
Test case is disabled by omitting the i18n attribute.
<div>{
  apples, plural,
  =1 {
    One
    apple.
  }
  =other {
    Many
    apples.
  }
}</div>"#;

    const INDENTED_SRC: &str = r#"<div id="container">
  <div i18n>
    Hello, World!
  </div>
  <div i18n>
    Hello {{ abc }}
  </div>
  <div i18n>
    Start {{ abc }} End
  </div>
  <div i18n>
    {{ first }} middle {{ end }}
  </div>
  <div i18n>
    <a href="/foo">
      Foo
    </a>
  </div>
  <div i18n>
    Before
    <a href="/foo">Link</a>
    After
  </div>
  <div i18n>
    <input type="text" />
  </div>
  <div i18n>
    Before <input type="text" /> After
  </div>
  <div i18n>{
    apples, plural,
    =1 {One apple.}
    =other {Many apples.}
  }</div>
  <div i18n>{
    apples, plural,
    =other {{bananas, plural,
      =other{Many apples and bananas.}
    }}
  }</div>

  i18nPreserveWhitespaceForLegacyExtraction does not support indenting ICU case text.
  Test case is disabled by omitting the i18n attribute.
  <div>{
    apples, plural,
    =1 {
      One
      apple.
    }
    =other {
      Many
      apples.
    }
  }</div>
</div>"#;

    #[test]
    fn from_indenting_a_message() {
        let initial = extract_messages_ws(UNINDENTED_SRC, false);
        let indented = extract_messages_ws(INDENTED_SRC, false);

        assert_eq!(indented.len(), 10);
        let indented_ids: Vec<&str> = indented.iter().map(|m| m.id.as_str()).collect();
        let init_ids: Vec<&str> = initial.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(indented_ids, init_ids);
    }

    const LINE_WRAP_INITIAL: &str = r#"<div i18n>
  This is a long message which maybe
  exceeds line length.
</div>
<div i18n>
  Hello {{ veryLongExpressionWhichMaybeExceedsLineLength | async }}
</div>
<div i18n>
  This is a long {{ abc }} which maybe
  exceeds line length.
</div>
<div i18n>
  {{ first }} long message {{ end }}
</div>
<div i18n>
  <a href="/foo" veryLongAttributeWhichMaybeExceedsLineLength>
    This is a long message which maybe
    exceeds line length.
  </a>
</div>
<div i18n>
  This is a
  long <a href="/foo" veryLongAttributeWhichMaybeExceedsLineLength>message</a> which
  maybe exceeds line length.
</div>
<div i18n>
  <input type="text" veryLongAttributeWhichMaybeExceedsLineLength />
</div>
<div i18n>
  Before <input type="text" veryLongAttributeWhichMaybeExceedsLineLength /> After
</div>

i18nPreserveWhitespaceForLegacyExtraction does not support line wrapping ICU case text.
Test case is disabled by omitting the i18n attribute.
<div>{
  apples, plural, =other {Very long text which maybe exceeds line length.}
}</div>"#;

    const LINE_WRAP_ADJUSTED: &str = r#"<div i18n>
  This is a long message which
  maybe exceeds line length.
</div>
<div i18n>
  Hello {{
    veryLongExpressionWhichMaybeExceedsLineLength
    | async
  }}
</div>
<div i18n>
  This is a long {{ abc }} which
  maybe exceeds line length.
</div>
<div i18n>
  {{ first }}
  long message
  {{ end }}
</div>
<div i18n>
  <a
      href="/foo"
      veryLongAttributeWhichMaybeExceedsLineLength>
    This is a long message which
    maybe exceeds line length.
  </a>
</div>
<div i18n>
  This is a long
  <a
      href="/foo"
      veryLongAttributeWhichMaybeExceedsLineLength>
    message
  </a>
  which maybe exceeds line length.
</div>
<div i18n>
  <input
    type="text"
    veryLongAttributeWhichMaybeExceedsLineLength
  />
</div>
<div i18n>
  Before
  <input
    type="text"
    veryLongAttributeWhichMaybeExceedsLineLength
  />
  After
</div>

i18nPreserveWhitespaceForLegacyExtraction does not support line wrapping ICU case text.
Test case is disabled by omitting the i18n attribute.
<div>{
  apples, plural, =other {
    Very long text which
    maybe exceeds line length.
  }
}</div>"#;

    #[test]
    fn from_adjusting_line_wrapping() {
        let initial = extract_messages_ws(LINE_WRAP_INITIAL, false);
        let adjusted = extract_messages_ws(LINE_WRAP_ADJUSTED, false);

        assert_eq!(adjusted.len(), 8);
        let adj_ids: Vec<&str> = adjusted.iter().map(|m| m.id.as_str()).collect();
        let init_ids: Vec<&str> = initial.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(adj_ids, init_ids);
    }

    const SIGNIFICANT_WS_INITIAL: &str = r#"<div i18n> Hello, World! </div>
<div i18n> Hello {{ abc }} </div>
<div i18n> Start {{ abc }} End </div>
<div i18n> {{ first }} middle {{ end }} </div>
<div i18n> <a href="/foo">Foo</a> </div>
<div i18n><a href="/foo"> Foo </a></div>
<div i18n> Before <a href="/foo">Link</a> After </div>
<div i18n> <input type="text" /> </div>
<div i18n> Before <input type="text" /> After </div>

i18nPreserveWhitespaceForLegacyExtraction does not support trimming ICU case text.
Test case is disabled by omitting the i18n attribute.
<div>Hello {
  apples, plural,
  =1 { One apple. }
  =other { Many apples. }
}</div>"#;

    const SIGNIFICANT_WS_TRIMMED: &str = r#"<div i18n>Hello, World!</div>
<div i18n>Hello {{ abc }}</div>
<div i18n>Start {{ abc }} End</div>
<div i18n>{{ first }} middle {{ end }}</div>
<div i18n><a href="/foo">Foo</a></div>
<div i18n><a href="/foo">Foo</a></div>
<div i18n>Before <a href="/foo">Link</a> After</div>
<div i18n><input type="text" /></div>
<div i18n>Before <input type="text" /> After</div>

i18nPreserveWhitespaceForLegacyExtraction does not support trimming ICU case text.
Test case is disabled by omitting the i18n attribute.
<div>Hello {
  apples, plural,
  =1 {One apple.}
  =other {Many apples.}
}</div>"#;

    #[test]
    fn from_trimming_significant_whitespace() {
        let initial = extract_messages_ws(SIGNIFICANT_WS_INITIAL, false);
        let trimmed = extract_messages_ws(SIGNIFICANT_WS_TRIMMED, false);

        assert_eq!(trimmed.len(), 9);
        assert_eq!(trimmed, initial);
    }
}
