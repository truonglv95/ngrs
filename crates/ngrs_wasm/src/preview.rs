//! Rust/WASM HTML + `<script type="importmap">` + HMR bootstrap assembler for the browser sandbox.

use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SandboxPreviewInput {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub user_html: String,
    #[serde(default)]
    pub css_text: String,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub vendor_modules: BTreeMap<String, String>,
    #[serde(default)]
    pub external_imports: BTreeMap<String, String>,
    #[serde(default)]
    pub hmr_updates: BTreeMap<String, String>,
    #[serde(default)]
    pub entry_src: Option<String>,
}

fn find_ascii_case_insensitive(haystack: &str, needle_lower: &str, from: usize) -> Option<usize> {
    if from >= haystack.len() || needle_lower.is_empty() {
        return None;
    }
    let bytes = haystack.as_bytes();
    let nbytes = needle_lower.as_bytes();
    if bytes.len() < from + nbytes.len() {
        return None;
    }
    for idx in from..=(bytes.len() - nbytes.len()) {
        if bytes[idx..idx + nbytes.len()]
            .iter()
            .zip(nbytes.iter())
            .all(|(a, b)| a.to_ascii_lowercase() == *b)
        {
            return Some(idx);
        }
    }
    None
}

fn extract_tag_inner<'a>(html: &'a str, tag_lower: &str) -> Option<&'a str> {
    let open_pat = format!("<{tag_lower}");
    let close_pat = format!("</{tag_lower}>");
    let mut pos = 0;
    while let Some(open_idx) = find_ascii_case_insensitive(html, &open_pat, pos) {
        let after_name = open_idx + open_pat.len();
        let next_ch = html.as_bytes().get(after_name).copied();
        if !matches!(next_ch, Some(b'>' | b' ' | b'\t' | b'\r' | b'\n')) {
            pos = after_name;
            continue;
        }
        let open_end = html[after_name..].find('>')? + after_name + 1;
        let close_idx = find_ascii_case_insensitive(html, &close_pat, open_end)?;
        return Some(&html[open_end..close_idx]);
    }
    None
}

fn extract_head_passthrough_tags(user_html: &str) -> String {
    let Some(head_inner) = extract_tag_inner(user_html, "head") else {
        return String::new();
    };
    let mut tags: Vec<&str> = Vec::new();
    let bytes = head_inner.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let Some(rel_lt) = head_inner[i..].find('<') else {
            break;
        };
        let lt = i + rel_lt;
        let rest = &head_inner[lt..];
        let lower_prefix: String = rest.chars().take(8).collect::<String>().to_ascii_lowercase();
        let is_style = lower_prefix.starts_with("<style")
            && rest
                .as_bytes()
                .get(6)
                .is_some_and(|c| matches!(c, b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/'));
        let is_link = lower_prefix.starts_with("<link")
            && rest
                .as_bytes()
                .get(5)
                .is_some_and(|c| matches!(c, b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/'));
        let is_meta = lower_prefix.starts_with("<meta")
            && rest
                .as_bytes()
                .get(5)
                .is_some_and(|c| matches!(c, b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/'));
        if is_style {
            if let Some(gt_rel) = rest.find('>') {
                let after_gt = lt + gt_rel + 1;
                if let Some(close_idx) =
                    find_ascii_case_insensitive(head_inner, "</style>", after_gt)
                {
                    let end = close_idx + "</style>".len();
                    tags.push(&head_inner[lt..end]);
                    i = end;
                    continue;
                }
            }
        } else if (is_link || is_meta)
            && let Some(gt_rel) = rest.find('>')
        {
            let end = lt + gt_rel + 1;
            let raw_tag = &head_inner[lt..end];
            if !raw_tag.to_ascii_lowercase().contains("charset") {
                tags.push(raw_tag);
            }
            i = end;
            continue;
        }
        i = lt + 1;
    }
    tags.join("\n  ")
}

fn escape_json_for_inline_script(json: &str) -> String {
    let mut out = String::with_capacity(json.len() + 16);
    let mut cursor = 0;
    while let Some(idx) = find_ascii_case_insensitive(json, "</script>", cursor) {
        out.push_str(&json[cursor..idx]);
        out.push_str("<\\/script>");
        cursor = idx + "</script>".len();
    }
    out.push_str(&json[cursor..]);
    out
}

pub fn assemble_sandbox_preview_html_impl(input_json: &str) -> String {
    let input: SandboxPreviewInput = match serde_json::from_str(input_json) {
        Ok(v) => v,
        Err(_) => {
            return "<!doctype html><html><body>Invalid preview input</body></html>".to_owned();
        }
    };
    let is_published = input.mode.as_deref() == Some("published");
    let theme = match input.theme.as_deref() {
        Some("light") => "light",
        _ => "dark",
    };
    let user_html = if input.user_html.trim().is_empty() {
        "<app-root></app-root>"
    } else {
        input.user_html.as_str()
    };
    let head_tags = extract_head_passthrough_tags(user_html);
    let body_html = extract_tag_inner(user_html, "body").unwrap_or(
        if find_ascii_case_insensitive(user_html, "<html", 0).is_some() {
            "<app-root></app-root>"
        } else {
            user_html
        },
    );

    let safe_vendor = escape_json_for_inline_script(
        &serde_json::to_string(&input.vendor_modules).unwrap_or_else(|_| "{}".to_owned()),
    );
    let safe_external = escape_json_for_inline_script(
        &serde_json::to_string(&input.external_imports).unwrap_or_else(|_| "{}".to_owned()),
    );

    if is_published {
        let entry_spec = input
            .entry_src
            .as_deref()
            .unwrap_or("__ngrs_vfs__/src/main.js");
        return format!(
            r#"<!doctype html>
<html lang="en" data-theme="{theme}">
<head>
  <meta charset="utf-8" />
  <title>ngrs Published App</title>
  {head_tags}
  <style>{css}</style>
  <script>
    (function () {{
      var mods = {safe_vendor};
      var imports = {safe_external};
      for (var k in mods) {{
        if (Object.prototype.hasOwnProperty.call(mods, k)) {{
          imports[k] = URL.createObjectURL(new Blob([mods[k]], {{ type: 'text/javascript' }}));
        }}
      }}
      var im = document.createElement('script');
      im.type = 'importmap';
      im.textContent = JSON.stringify({{ imports: imports }});
      document.head.appendChild(im);
    }})();
  </script>
</head>
<body>
  {body_html}
  <script type="module">import '{entry_spec}';</script>
</body>
</html>"#,
            css = input.css_text
        );
    }

    let safe_hmr = escape_json_for_inline_script(
        &serde_json::to_string(&input.hmr_updates).unwrap_or_else(|_| "{}".to_owned()),
    );
    let entry_src = input.entry_src.as_deref().unwrap_or("./src/main.js");

    format!(
        r#"<!doctype html>
<html lang="en" data-theme="{theme}">
<head>
  <meta charset="utf-8" />
  <title>ngrs + Dockrs App</title>
  {head_tags}
  <style id="ngrs-global-style">{css}</style>
  <script>
    (function () {{
      var v = {safe_vendor};
      var imports = {safe_external};
      for (var k in v) {{
        if (Object.prototype.hasOwnProperty.call(v, k)) {{
          imports[k] = URL.createObjectURL(new Blob([v[k]], {{ type: 'text/javascript' }}));
        }}
      }}
      var im = document.createElement('script');
      im.type = 'importmap';
      im.textContent = JSON.stringify({{ imports: imports }});
      document.head.appendChild(im);

      var hmrBlobs = {{}};
      var setHmrMap = function (map) {{
        for (var id in map) {{
          if (Object.prototype.hasOwnProperty.call(map, id)) {{
            var u = URL.createObjectURL(new Blob([map[id]], {{ type: 'text/javascript' }}));
            var noSlash = id.replace(/^\/+/, '');
            hmrBlobs[id] = u;
            hmrBlobs[noSlash] = u;
            hmrBlobs[encodeURIComponent(noSlash)] = u;
          }}
        }}
      }};
      setHmrMap({safe_hmr});

      var listeners = [];
      globalThis.__ngrsHot = {{
        on: function (ev, cb) {{
          if (ev === 'angular:component-update' && typeof cb === 'function') {{
            listeners.push(cb);
          }}
        }}
      }};
      globalThis.__ngrsGetHmrUrl = function (id) {{
        return hmrBlobs[id] || hmrBlobs['/' + id] || '';
      }};

      (function () {{
        var fmt = function (args) {{
          var parts = [];
          for (var i = 0; i < args.length; i++) {{
            var a = args[i];
            if (a instanceof Error) parts.push(a.stack || a.message || String(a));
            else if (typeof a === 'object' && a !== null) {{
              try {{ parts.push(JSON.stringify(a)); }} catch (e) {{ parts.push(String(a)); }}
            }} else parts.push(String(a));
          }}
          return parts.join(' ');
        }};
        ['log', 'info', 'warn', 'error'].forEach(function (lvl) {{
          var orig = console[lvl];
          console[lvl] = function () {{
            try {{ parent.postMessage({{ source: 'ngrs-runtime-console', level: lvl, text: fmt(arguments) }}, '*'); }} catch (e) {{}}
            if (orig) return orig.apply(console, arguments);
          }};
        }});
        window.addEventListener('error', function (ev) {{
          try {{
            var msg = ev.error && ev.error.stack ? ev.error.stack : (ev.message || 'Runtime Error');
            parent.postMessage({{ source: 'ngrs-runtime-console', level: 'error', text: msg }}, '*');
          }} catch (e) {{}}
        }});
        window.addEventListener('unhandledrejection', function (ev) {{
          try {{
            var r = ev.reason;
            var msg = 'Unhandled Promise Rejection: ' + (r && r.stack ? r.stack : String(r));
            parent.postMessage({{ source: 'ngrs-runtime-console', level: 'error', text: msg }}, '*');
          }} catch (e) {{}}
        }});
      }})();

      window.addEventListener('message', function (ev) {{
        var d = ev.data;
        if (!d || typeof d !== 'object') return;
        if (d.source === 'ngrs-pg-theme') {{
          document.documentElement.setAttribute('data-theme', d.theme === 'light' ? 'light' : 'dark');
        }} else if (d.source === 'ngrs-hmr-css') {{
          var el = document.getElementById('ngrs-global-style');
          if (el) el.textContent = d.css || '';
        }} else if (d.source === 'ngrs-hmr-update') {{
          if (d.updates) setHmrMap(d.updates);
          var ts = Date.now();
          var ids = Array.isArray(d.changedIds) ? d.changedIds : [];
          for (var i = 0; i < ids.length; i++) {{
            for (var j = 0; j < listeners.length; j++) {{
              try {{ listeners[j]({{ id: ids[i], timestamp: ts }}); }} catch (e) {{}}
            }}
          }}
        }}
      }});
    }})();
  </script>
</head>
<body>
  {body_html}
  <script type="module" src="{entry_src}"></script>
</body>
</html>"#,
        css = input.css_text
    )
}

#[cfg(test)]
mod tests {
    use super::assemble_sandbox_preview_html_impl;

    #[test]
    fn assembles_live_and_published_sandbox_html_safely() {
        let input = serde_json::json!({
            "mode": "live",
            "theme": "light",
            "userHtml": "<html><head><meta charset=\"utf-8\"><link rel=\"stylesheet\" href=\"https://fonts.example/icon.css\"></head><body><app-root>loading</app-root></body></html>",
            "cssText": "body { margin: 0; }",
            "vendorModules": {
                "@angular/core": "export const BAD = '</script>';"
            },
            "externalImports": {
                "dayjs": "https://esm.sh/dayjs"
            },
            "hmrUpdates": {
                "/src/app/app.component.ts@AppComponent": "export default function() {}"
            }
        });
        let html = assemble_sandbox_preview_html_impl(&input.to_string());
        assert!(html.contains("data-theme=\"light\""));
        assert!(html.contains("https://fonts.example/icon.css"));
        assert!(html.contains("<app-root>loading</app-root>"));
        assert!(html.contains("<\\/script>"));
        assert!(html.contains("globalThis.__ngrsHot"));

        let pub_input = serde_json::json!({
            "mode": "published",
            "theme": "dark",
            "userHtml": "<app-root></app-root>",
            "cssText": "h1{color:red}",
            "vendorModules": { "__ngrs_vfs__/src/main.js": "console.log(1);" },
            "externalImports": { "@angular/core": "https://ngrs.dev/vendor/angular/core.mjs" }
        });
        let pub_html = assemble_sandbox_preview_html_impl(&pub_input.to_string());
        assert!(pub_html.contains("ngrs Published App"));
        assert!(pub_html.contains("import '__ngrs_vfs__/src/main.js';"));
    }
}
