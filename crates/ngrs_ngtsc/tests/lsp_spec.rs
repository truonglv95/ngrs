use std::fs;
use std::io::Cursor;
use std::sync::Arc;

use ngrs_ngtsc::file_system::{OsFileSystem, set_global_file_system};
use ngrs_ngtsc::lsp::{
    AngularLanguageServer, fs_path_to_uri, read_lsp_message, write_lsp_message,
};
use serde_json::{Value, json};

fn encode_messages(msgs: &[Value]) -> Vec<u8> {
    let mut buf = Vec::new();
    for m in msgs {
        write_lsp_message(&mut buf, m).expect("encode LSP message");
    }
    buf
}

fn decode_all_messages(raw: &[u8]) -> Vec<Value> {
    let mut cursor = Cursor::new(raw);
    let mut out = Vec::new();
    while let Ok(Some(msg)) = read_lsp_message(&mut cursor) {
        out.push(msg);
    }
    out
}

#[test]
fn lsp_full_angular_language_service_parity() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-full-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&core_dir).unwrap();

    fs::write(
        core_dir.join("package.json"),
        r#"{"name":"@angular/core","version":"21.0.0","types":"./index.d.ts"}"#,
    )
    .unwrap();
    fs::write(
        core_dir.join("index.d.ts"),
        "export interface Component { selector?: string; standalone?: boolean; imports?: any[]; template?: string; templateUrl?: string; }\nexport declare function Component(m: Component): ClassDecorator;\nexport declare function Input(): PropertyDecorator;\nexport declare function Output(): PropertyDecorator;\nexport declare class EventEmitter<T = any> { emit(v?: T): void; }\n",
    )
    .unwrap();

    fs::write(
        tmp_dir.join("tsconfig.app.json"),
        r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true
  },
  "angularCompilerOptions": {
    "strictTemplates": true
  },
  "files": ["src/app.component.ts", "src/user-card.component.ts"]
}"#,
    )
    .unwrap();

    let card_ts = src_dir.join("user-card.component.ts");
    fs::write(
        &card_ts,
        "import { Component, Input, Output, EventEmitter } from '@angular/core';\n\n@Component({\n  selector: 'app-user-card',\n  standalone: true,\n  template: `<div>{{ label }}</div>`,\n})\nexport class UserCardComponent {\n  @Input() label: string = '';\n  @Output() saved = new EventEmitter<string>();\n}\n",
    )
    .unwrap();

    let ts_path = src_dir.join("app.component.ts");
    let html_path = src_dir.join("app.component.html");
    fs::write(
        &ts_path,
        "import { Component } from '@angular/core';\n\n@Component({\n  selector: 'app-root',\n  standalone: true,\n  imports: [],\n  templateUrl: './app.component.html',\n})\nexport class AppComponent {\n  readonly title: string = 'Hello LSP';\n  readonly items: string[] = ['a', 'b'];\n  onSave(name: string, force: boolean): void {}\n}\n",
    )
    .unwrap();

    let html_content = concat!(
        "<h1>{{ title }}</h1>\n",
        "@for (item of items; track item) {\n",
        "  <app-user-card [label]=\"item\" (saved)=\"onSave(item, true)\"></app-user-card>\n",
        "}\n",
        "@"
    );
    fs::write(&html_path, html_content).unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&html_path.to_string_lossy());
    let ts_uri = fs_path_to_uri(&ts_path.to_string_lossy());
    let card_uri = fs_path_to_uri(&card_ts.to_string_lossy());

    let input_bytes = encode_messages(&[
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "rootUri": root_uri, "capabilities": {} }
        }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        // Open HTML (app-user-card is NOT in imports yet -> NG8001!)
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": {
                "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": html_content }
            }
        }),
        // 2. Attribute completions inside `<app-user-card [label]` -> should include `[label]` and `(saved)`
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 18 } }
        }),
        // 3. Control-flow + member completions on line 4 (`@`)
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 4, "character": 1 } }
        }),
        // 4. Hover on `[label]` input -> resolves to UserCardComponent.label
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "textDocument/hover",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 18 } }
        }),
        // 5. Definition on `<app-user-card>` -> jumps to user-card.component.ts
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "textDocument/definition",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 6 } }
        }),
        // 6. SignatureHelp inside `onSave(item, true)` -> activeParameter: 1
        json!({
            "jsonrpc": "2.0", "id": 6, "method": "textDocument/signatureHelp",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 54 } }
        }),
        // 7. Cross-file References on `title` -> finds both app.component.html & app.component.ts
        json!({
            "jsonrpc": "2.0", "id": 7, "method": "textDocument/references",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 8 }, "context": { "includeDeclaration": true } }
        }),
        // 8. Cross-file Rename on `title` -> `pageTitle` in both .html and .ts
        json!({
            "jsonrpc": "2.0", "id": 8, "method": "textDocument/rename",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 8 }, "newName": "pageTitle" }
        }),
        // 9. CodeAction quick fix for NG8001 -> auto-import UserCardComponent into imports: []
        json!({
            "jsonrpc": "2.0", "id": 9, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": html_uri },
                "range": { "start": { "line": 2, "character": 2 }, "end": { "line": 2, "character": 16 } },
                "context": {
                    "diagnostics": [{
                        "code": "NG8001",
                        "message": "'app-user-card' is not a known element",
                        "range": { "start": { "line": 2, "character": 2 }, "end": { "line": 2, "character": 16 } }
                    }]
                }
            }
        }),
        // 10. Document Symbols
        json!({
            "jsonrpc": "2.0", "id": 10, "method": "textDocument/documentSymbol",
            "params": { "textDocument": { "uri": html_uri } }
        }),
        // 11. Folding Ranges (multiline `@for` block)
        json!({
            "jsonrpc": "2.0", "id": 11, "method": "textDocument/foldingRange",
            "params": { "textDocument": { "uri": html_uri } }
        }),
        // 12. Linked Editing Range on `<app-user-card>` <-> `</app-user-card>`
        json!({
            "jsonrpc": "2.0", "id": 12, "method": "textDocument/linkedEditingRange",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 6 } }
        }),
        // 13. Semantic Tokens
        json!({
            "jsonrpc": "2.0", "id": 13, "method": "textDocument/semanticTokens/full",
            "params": { "textDocument": { "uri": html_uri } }
        }),
        // 14. Inlay Hints
        json!({
            "jsonrpc": "2.0", "id": 14, "method": "textDocument/inlayHint",
            "params": { "textDocument": { "uri": html_uri } }
        }),
        // 15. Inline template hover inside `user-card.component.ts` (`{{ label }}` on line 5, char 22)
        json!({
            "jsonrpc": "2.0", "id": 15, "method": "textDocument/hover",
            "params": { "textDocument": { "uri": card_uri }, "position": { "line": 5, "character": 22 } }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);

    let mut reader = Cursor::new(input_bytes);
    let mut output_bytes = Vec::new();
    let mut server = AngularLanguageServer::new();
    server.run_stdio(&mut reader, &mut output_bytes).unwrap();

    let responses = decode_all_messages(&output_bytes);
    let by_id = |req_id: i64| -> &Value {
        responses
            .iter()
            .find(|m| m.get("id") == Some(&json!(req_id)))
            .unwrap_or_else(|| panic!("missing response for id={req_id}"))
    };

    // 1. Capabilities
    let caps = &by_id(1)["result"]["capabilities"];
    assert_eq!(caps["hoverProvider"], true);
    assert_eq!(caps["definitionProvider"], true);
    assert_eq!(caps["referencesProvider"], true);
    assert_eq!(caps["documentSymbolProvider"], true);
    assert_eq!(caps["foldingRangeProvider"], true);
    assert_eq!(caps["linkedEditingRangeProvider"], true);
    assert_eq!(caps["inlayHintProvider"], true);

    // 2. Attribute completions on `<app-user-card>`
    let attr_labels: Vec<&str> = by_id(2)["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    assert!(attr_labels.contains(&"[label]"), "missing [label]: {attr_labels:?}");
    assert!(attr_labels.contains(&"(saved)"), "missing (saved): {attr_labels:?}");

    // 3. Control flow completions
    let cf_labels: Vec<&str> = by_id(3)["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    assert!(cf_labels.contains(&"@if"));
    assert!(cf_labels.contains(&"@for"));

    // 4. Hover on `[label]`
    let hover_txt = by_id(4)["result"]["contents"]["value"].as_str().unwrap_or("");
    assert!(hover_txt.contains("UserCardComponent.label"), "hover={hover_txt}");

    // 5. Definition on `<app-user-card>`
    assert_eq!(by_id(5)["result"]["uri"], card_uri);

    // 6. SignatureHelp on `onSave(item, true)`
    let sig = &by_id(6)["result"];
    assert_eq!(sig["activeParameter"], 1);
    assert!(
        sig["signatures"][0]["label"]
            .as_str()
            .unwrap_or("")
            .contains("name: string, force: boolean")
    );

    // 7. Cross-file References on `title`
    let refs = by_id(7)["result"].as_array().unwrap();
    assert!(refs.iter().any(|r| r["uri"] == html_uri));
    assert!(refs.iter().any(|r| r["uri"] == ts_uri));

    // 8. Cross-file Rename on `title` -> `pageTitle`
    let rename_changes = by_id(8)["result"]["changes"].as_object().unwrap();
    assert!(rename_changes.contains_key(&html_uri));
    assert!(rename_changes.contains_key(&ts_uri));

    // 9. Auto-import Quick Fix for NG8001
    let actions = by_id(9)["result"].as_array().unwrap();
    assert!(!actions.is_empty(), "expected NG8001 auto-import quick fix");
    assert!(actions[0]["title"].as_str().unwrap().contains("UserCardComponent"));
    let action_edits = actions[0]["edit"]["changes"][&ts_uri].as_array().unwrap();
    assert!(action_edits.len() >= 2, "should insert ES import + imports[] entry");

    // 10-14. Rich Editor Features
    assert!(!by_id(10)["result"].as_array().unwrap().is_empty(), "documentSymbol");
    assert!(!by_id(11)["result"].as_array().unwrap().is_empty(), "foldingRange");
    assert_eq!(by_id(12)["result"]["ranges"].as_array().unwrap().len(), 2, "linkedEditingRange");
    assert!(!by_id(13)["result"]["data"].as_array().unwrap().is_empty(), "semanticTokens");
    assert!(!by_id(14)["result"].as_array().unwrap().is_empty(), "inlayHint");

    // 15. Inline template hover in `user-card.component.ts`
    let inline_hover = by_id(15)["result"]["contents"]["value"].as_str().unwrap_or("");
    assert!(inline_hover.contains("label: string"), "inline_hover={inline_hover}");

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_node_modules_dts_dotted_completions_ng8002_ng8004_and_workspace_symbols() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-enterprise-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    let router_dir = tmp_dir.join("node_modules/@angular/router");
    let common_dir = tmp_dir.join("node_modules/@angular/common");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&core_dir).unwrap();
    fs::create_dir_all(&router_dir).unwrap();
    fs::create_dir_all(&common_dir).unwrap();

    fs::write(
        core_dir.join("package.json"),
        r#"{"name":"@angular/core","version":"21.0.0","types":"./index.d.ts"}"#,
    )
    .unwrap();
    fs::write(
        core_dir.join("index.d.ts"),
        "export interface Component { selector?: string; standalone?: boolean; imports?: any[]; templateUrl?: string; }\nexport declare function Component(m: Component): ClassDecorator;\n",
    )
    .unwrap();

    // Real Ivy `.d.ts` declarations in `node_modules` for RouterLink & DatePipe!
    fs::write(
        router_dir.join("index.d.ts"),
        "export declare class RouterLink {\n  static ɵdir: i0.ɵɵDirectiveDeclaration<RouterLink, \"[routerLink]\", never, { \"routerLink\": { \"alias\": \"routerLink\"; \"required\": false; }; }, {}, never, never, true, never>;\n}\n",
    )
    .unwrap();
    fs::write(
        common_dir.join("index.d.ts"),
        "export declare class DatePipe {\n  static ɵpipe: i0.ɵɵPipeDeclaration<DatePipe, \"date\", true>;\n}\n",
    )
    .unwrap();

    fs::write(
        tmp_dir.join("tsconfig.app.json"),
        r#"{
  "compilerOptions": { "target": "ES2022", "module": "ES2022", "moduleResolution": "bundler", "experimentalDecorators": true },
  "files": ["src/app.component.ts"]
}"#,
    )
    .unwrap();

    let ts_path = src_dir.join("app.component.ts");
    let html_path = src_dir.join("app.component.html");
    fs::write(
        &ts_path,
        "import { Component } from '@angular/core';\n\nexport interface User {\n  email: string;\n  age: number;\n}\n\n@Component({\n  selector: 'app-root',\n  standalone: true,\n  imports: [],\n  templateUrl: './app.component.html',\n})\nexport class AppComponent {\n  user!: User;\n  users: User[] = [];\n}\n",
    )
    .unwrap();

    let html_text = concat!(
        "{{ user. }}\n",
        "@for (item of users; track item) {\n",
        "  {{ item. }}\n",
        "}\n"
    );
    fs::write(&html_path, html_text).unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&html_path.to_string_lossy());
    let ts_uri = fs_path_to_uri(&ts_path.to_string_lossy());

    let input_bytes = encode_messages(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": root_uri, "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": html_text } }
        }),
        // 2. Dotted completion on `user.` (line 0, char 8) -> `email`, `age`
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 8 } }
        }),
        // 3. Dotted completion on `@for` item `item.` (line 2, char 10) -> `email`, `age`
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 10 } }
        }),
        // 4. NG8002 auto-import Quick Fix for `[routerLink]` -> `import { RouterLink } from '@angular/router'`
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": html_uri },
                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } },
                "context": {
                    "diagnostics": [{
                        "code": "NG8002",
                        "message": "Can't bind to 'routerLink' since it isn't a known property of 'a'.",
                        "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } }
                    }]
                }
            }
        }),
        // 5. NG8004 auto-import Quick Fix for `| date` -> `import { DatePipe } from '@angular/common'`
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": html_uri },
                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } },
                "context": {
                    "diagnostics": [{
                        "code": "NG8004",
                        "message": "No pipe found with name 'date'.",
                        "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } }
                    }]
                }
            }
        }),
        // 6. workspace/symbol search for "RouterLink"
        json!({
            "jsonrpc": "2.0", "id": 6, "method": "workspace/symbol",
            "params": { "query": "RouterLink" }
        }),
        // 7. Incremental ranged didChange (textDocumentSync: 2)
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didChange",
            "params": {
                "textDocument": { "uri": html_uri, "version": 2 },
                "contentChanges": [{
                    "range": { "start": { "line": 0, "character": 8 }, "end": { "line": 0, "character": 8 } },
                    "text": "email"
                }]
            }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);

    let mut reader = Cursor::new(input_bytes);
    let mut output_bytes = Vec::new();
    let mut server = AngularLanguageServer::new();
    server.run_stdio(&mut reader, &mut output_bytes).unwrap();

    let responses = decode_all_messages(&output_bytes);
    let by_id = |req_id: i64| -> &Value {
        responses
            .iter()
            .find(|m| m.get("id") == Some(&json!(req_id)))
            .unwrap_or_else(|| panic!("missing response for id={req_id}"))
    };

    assert_eq!(by_id(1)["result"]["capabilities"]["textDocumentSync"], 2);
    assert_eq!(by_id(1)["result"]["capabilities"]["workspaceSymbolProvider"], true);

    // Dotted `user.` completions
    let user_props: Vec<&str> = by_id(2)["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    assert!(user_props.contains(&"email"), "user. props={user_props:?}");
    assert!(user_props.contains(&"age"), "user. props={user_props:?}");

    // Dotted `@for` `item.` completions
    let item_props: Vec<&str> = by_id(3)["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    assert!(item_props.contains(&"email"), "item. props={item_props:?}");
    assert!(item_props.contains(&"age"), "item. props={item_props:?}");

    // NG8002 RouterLink auto-import from `@angular/router`
    let ng8002_actions = by_id(4)["result"].as_array().unwrap();
    assert!(!ng8002_actions.is_empty(), "expected RouterLink auto-import");
    let router_import_edit = ng8002_actions[0]["edit"]["changes"][&ts_uri][0]["newText"]
        .as_str()
        .unwrap_or("");
    assert!(
        router_import_edit.contains("import { RouterLink } from '@angular/router'"),
        "unexpected edit: {router_import_edit}"
    );

    // NG8004 DatePipe auto-import from `@angular/common`
    let ng8004_actions = by_id(5)["result"].as_array().unwrap();
    assert!(!ng8004_actions.is_empty(), "expected DatePipe auto-import");
    let pipe_import_edit = ng8004_actions[0]["edit"]["changes"][&ts_uri][0]["newText"]
        .as_str()
        .unwrap_or("");
    assert!(
        pipe_import_edit.contains("import { DatePipe } from '@angular/common'"),
        "unexpected edit: {pipe_import_edit}"
    );

    // workspace/symbol finds RouterLink from node_modules
    let ws_syms = by_id(6)["result"].as_array().unwrap();
    assert!(ws_syms.iter().any(|s| s["name"].as_str().unwrap_or("").contains("RouterLink")));

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_tcb_type_definition_builtin_hover_completion_resolve_codelens_get_tcb_and_typed_inlay_hints() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-tcb-1to1-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&core_dir).unwrap();

    fs::write(
        core_dir.join("package.json"),
        r#"{"name":"@angular/core","version":"21.0.0","types":"./index.d.ts"}"#,
    )
    .unwrap();
    fs::write(core_dir.join("index.d.ts"), ngrs_ngtsc::core::DEFAULT_ANGULAR_CORE_DTS).unwrap();

    fs::write(
        tmp_dir.join("tsconfig.app.json"),
        r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true,
    "strict": true
  },
  "angularCompilerOptions": {
    "strictTemplates": true
  },
  "files": ["src/models.ts", "src/badge.component.ts", "src/app.component.ts"]
}"#,
    )
    .unwrap();

    let models_ts = src_dir.join("models.ts");
    fs::write(
        &models_ts,
        "export interface Profile {\n  city: string;\n}\nexport interface User {\n  id: number;\n  profile: Profile;\n}\n",
    )
    .unwrap();

    let badge_ts = src_dir.join("badge.component.ts");
    fs::write(
        &badge_ts,
        "import { Component } from '@angular/core';\n\n@Component({\n  selector: 'app-badge',\n  standalone: true,\n  template: `<span>Badge</span>`,\n})\nexport class BadgeComponent {}\n",
    )
    .unwrap();

    let app_ts = src_dir.join("app.component.ts");
    let app_html = src_dir.join("app.component.html");
    let app_ts_text = concat!(
        "import { Component } from '@angular/core';\n",
        "import { User } from './models';\n\n",
        "@Component({\n",
        "  selector: 'app-root',\n",
        "  standalone: true,\n",
        "  imports: [],\n",
        "  templateUrl: './app.component.html',\n",
        "})\n",
        "export class AppComponent {\n",
        "  user!: User;\n",
        "  users: User[] = [];\n",
        "  /** @deprecated Use `user` instead. */\n",
        "  legacyName = 'old';\n",
        "}\n"
    );
    fs::write(&app_ts, app_ts_text).unwrap();

    let app_html_text = concat!(
        "{{ user.profile.city }}\n",
        "@for (u of users; track u.id) {\n",
        "  @let total = 42;\n",
        "  {{ legacyName }} {{ total }}\n",
        "}\n",
        "@defer (on viewport) {\n",
        "  <app-badge></app-badge>\n",
        "} @placeholder {\n",
        "  <span>Loading...</span>\n",
        "}\n"
    );
    fs::write(&app_html, app_html_text).unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&app_html.to_string_lossy());
    let ts_uri = fs_path_to_uri(&app_ts.to_string_lossy());
    let models_uri = fs_path_to_uri(&models_ts.to_string_lossy());

    let input_bytes = encode_messages(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": root_uri, "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": app_html_text } }
        }),
        // 2. Deep TCB hover on `city` in `{{ user.profile.city }}` (line 0, char 17)
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "textDocument/hover",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 17 } }
        }),
        // 3. `textDocument/typeDefinition` on `user` (line 0, char 4) -> jumps to `models.ts` `interface User`!
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/typeDefinition",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 4 } }
        }),
        // 4. Built-in `@defer` hover on line 5, char 2
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "textDocument/hover",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 5, "character": 2 } }
        }),
        // 5. `templateUrl` Go-to-Definition in `app.component.ts` (line 7, char 20) -> jumps to `app.component.html`!
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "textDocument/definition",
            "params": { "textDocument": { "uri": ts_uri }, "position": { "line": 7, "character": 20 } }
        }),
        // 6. Element tag completion on `<app-b` (line 6, char 8) -> returns out-of-scope `app-badge` with auto-import `data`
        json!({
            "jsonrpc": "2.0", "id": 6, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 6, "character": 8 } }
        }),
        // 7. CodeLens on `app.component.html` -> `Used as templateUrl in AppComponent`
        json!({
            "jsonrpc": "2.0", "id": 7, "method": "textDocument/codeLens",
            "params": { "textDocument": { "uri": html_uri } }
        }),
        // 8. `angular/getTcb` on `{{ user.profile.city }}`
        json!({
            "jsonrpc": "2.0", "id": 8, "method": "angular/getTcb",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 17 } }
        }),
        // 9. `angular/getComponentsWithTemplateFile` & `angular/getTemplateLocationForComponent`
        json!({
            "jsonrpc": "2.0", "id": 9, "method": "angular/getComponentsWithTemplateFile",
            "params": { "textDocument": { "uri": html_uri } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 10, "method": "angular/getTemplateLocationForComponent",
            "params": { "textDocument": { "uri": ts_uri }, "position": { "line": 10, "character": 5 } }
        }),
        // 11. Typed Inlay Hints (`: User` for `u` and `: number` for `total`)
        json!({
            "jsonrpc": "2.0", "id": 11, "method": "textDocument/inlayHint",
            "params": { "textDocument": { "uri": html_uri } }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);

    let mut reader = Cursor::new(input_bytes);
    let mut output_bytes = Vec::new();
    let mut server = AngularLanguageServer::new();
    server.run_stdio(&mut reader, &mut output_bytes).unwrap();

    let responses = decode_all_messages(&output_bytes);
    let by_id = |req_id: i64| -> &Value {
        responses
            .iter()
            .find(|m| m.get("id") == Some(&json!(req_id)))
            .unwrap_or_else(|| panic!("missing response for id={req_id}"))
    };

    // Deep TCB hover on `Profile.city: string`
    let city_hover = by_id(2)["result"]["contents"]["value"].as_str().unwrap_or("");
    assert!(city_hover.contains("Profile.city: string"), "city_hover={city_hover}");

    // `typeDefinition` jumps to `models.ts`
    assert_eq!(by_id(3)["result"]["uri"], models_uri);

    // Built-in `@defer` hover documentation
    let defer_hover = by_id(4)["result"]["contents"]["value"].as_str().unwrap_or("");
    assert!(defer_hover.contains("@defer") && defer_hover.contains("angular.dev/guide/templates/defer"), "defer_hover={defer_hover}");

    // `templateUrl` Go-to-Definition jumps to `app.component.html`
    assert_eq!(by_id(5)["result"]["uri"], html_uri);

    // Out-of-scope `<app-badge>` completion + `completionItem/resolve` auto-import test!
    let comp_items = by_id(6)["result"].as_array().unwrap();
    let badge_item = comp_items
        .iter()
        .find(|i| i["label"] == "app-badge")
        .expect("expected out-of-scope app-badge tag completion")
        .clone();
    assert!(badge_item["data"].is_object(), "expected auto-import data on app-badge");

    // Verify `completionItem/resolve` produces `additionalTextEdits`
    let resolve_in = encode_messages(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": root_uri, "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "completionItem/resolve", "params": badge_item }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);
    let mut r2 = Cursor::new(resolve_in);
    let mut o2 = Vec::new();
    AngularLanguageServer::new().run_stdio(&mut r2, &mut o2).unwrap();
    let res2 = decode_all_messages(&o2);
    let resolved_item = &res2.iter().find(|m| m.get("id") == Some(&json!(2))).unwrap()["result"];
    let add_edits = resolved_item["additionalTextEdits"].as_array().expect("additionalTextEdits");
    assert!(add_edits.len() >= 2, "expected ES import + imports[] edit: {add_edits:?}");

    // CodeLens
    let lenses = by_id(7)["result"].as_array().unwrap();
    assert_eq!(lenses[0]["command"]["title"], "Used as templateUrl in AppComponent");

    // `angular/getTcb`
    let tcb_res = &by_id(8)["result"];
    assert!(tcb_res["content"].as_str().unwrap_or("").contains("_tcb"), "tcb={tcb_res}");
    assert!(!tcb_res["selections"].as_array().unwrap().is_empty(), "expected TCB selection span");

    // Bidirectional template <-> component commands
    assert_eq!(by_id(9)["result"][0]["uri"], ts_uri);
    assert_eq!(by_id(10)["result"]["uri"], html_uri);

    // Real typed Inlay Hints (`: User` and `: number` / `: 42`)
    let hint_labels: Vec<&str> = by_id(11)["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|h| h["label"].as_str())
        .collect();
    assert!(hint_labels.iter().any(|l| l.contains("User")), "expected ': User' inlay hint, got {hint_labels:?}");
    assert!(hint_labels.iter().any(|l| l.contains("number") || l.contains("42")), "expected @let type inlay hint, got {hint_labels:?}");

    // Verify `@deprecated` `DiagnosticTag::Deprecated = 2` was published for `{{ legacyName }}`!
    let pub_diags: Vec<&Value> = responses
        .iter()
        .filter(|m| m.get("method") == Some(&json!("textDocument/publishDiagnostics")))
        .flat_map(|m| m["params"]["diagnostics"].as_array().unwrap().iter())
        .collect();
    assert!(
        pub_diags.iter().any(|d| {
            d["tags"]
                .as_array()
                .is_some_and(|t| t.contains(&json!(2)))
        }),
        "expected DiagnosticTag::Deprecated (2) on {{ legacyName }}, got {pub_diags:?}"
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_symbol_exact_rename_ignores_comments_handles_input_alias_selector_pipe_and_local_ref() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-rename-exact-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&core_dir).unwrap();
    fs::write(core_dir.join("package.json"), r#"{"name":"@angular/core","version":"21.0.0","types":"./index.d.ts"}"#).unwrap();
    fs::write(core_dir.join("index.d.ts"), ngrs_ngtsc::core::DEFAULT_ANGULAR_CORE_DTS).unwrap();

    fs::write(
        tmp_dir.join("tsconfig.app.json"),
        r#"{
  "compilerOptions": { "target": "ES2022", "module": "ES2022", "moduleResolution": "bundler", "experimentalDecorators": true },
  "angularCompilerOptions": { "strictTemplates": true },
  "files": ["src/shout.pipe.ts", "src/badge.component.ts", "src/app.component.ts"]
}"#,
    )
    .unwrap();

    let pipe_ts = src_dir.join("shout.pipe.ts");
    fs::write(
        &pipe_ts,
        "import { Pipe, PipeTransform } from '@angular/core';\n\n@Pipe({ name: 'shout', standalone: true })\nexport class ShoutPipe implements PipeTransform {\n  transform(v: string): string { return v.toUpperCase(); }\n}\n",
    )
    .unwrap();

    let badge_ts = src_dir.join("badge.component.ts");
    fs::write(
        &badge_ts,
        "import { Component, Input } from '@angular/core';\n\n@Component({\n  selector: 'app-badge',\n  standalone: true,\n  template: `<span>{{ internalLabel }}</span>`,\n})\nexport class BadgeComponent {\n  @Input('cardLabel') internalLabel = '';\n}\n",
    )
    .unwrap();

    let app_ts = src_dir.join("app.component.ts");
    let app_html = src_dir.join("app.component.html");
    fs::write(
        &app_ts,
        concat!(
            "import { Component } from '@angular/core';\n",
            "import { BadgeComponent } from './badge.component';\n",
            "import { ShoutPipe } from './shout.pipe';\n\n",
            "// title in a comment MUST NOT be renamed!\n",
            "const UNRELATED_STRING = 'title';\n\n",
            "@Component({\n",
            "  selector: 'app-root',\n",
            "  standalone: true,\n",
            "  imports: [BadgeComponent, ShoutPipe],\n",
            "  templateUrl: './app.component.html',\n",
            "})\n",
            "export class AppComponent {\n",
            "  title = 'Hello';\n",
            "  readTitle(): string { return this.title; }\n",
            "}\n"
        ),
    )
    .unwrap();

    let html_text = concat!(
        "<div #boxRef id=\"b1\">{{ boxRef.id }}</div>\n",
        "<h1>{{ title | shout }}</h1>\n",
        "<app-badge [cardLabel]=\"title\"></app-badge>\n"
    );
    fs::write(&app_html, html_text).unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&app_html.to_string_lossy());
    let ts_uri = fs_path_to_uri(&app_ts.to_string_lossy());
    let badge_uri = fs_path_to_uri(&badge_ts.to_string_lossy());
    let pipe_uri = fs_path_to_uri(&pipe_ts.to_string_lossy());

    let input_bytes = encode_messages(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": root_uri, "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": html_text } }
        }),
        // 2. Rename `title` -> `heading` (line 1, char 8) — must NOT touch comment line 4 or string literal line 5!
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "textDocument/rename",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 1, "character": 8 }, "newName": "heading" }
        }),
        // 3. Rename aliased `[cardLabel]` -> `pillLabel` (line 2, char 14)
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/rename",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 14 }, "newName": "pillLabel" }
        }),
        // 4. Rename `<app-badge>` selector -> `app-pill` (line 2, char 4)
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "textDocument/rename",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 4 }, "newName": "app-pill" }
        }),
        // 5. Rename `| shout` pipe -> `yell` (line 1, char 17)
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "textDocument/rename",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 1, "character": 17 }, "newName": "yell" }
        }),
        // 6. Rename local `#boxRef` -> `panelRef` (line 0, char 25)
        json!({
            "jsonrpc": "2.0", "id": 6, "method": "textDocument/rename",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 25 }, "newName": "panelRef" }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);

    let mut reader = Cursor::new(input_bytes);
    let mut output_bytes = Vec::new();
    AngularLanguageServer::new().run_stdio(&mut reader, &mut output_bytes).unwrap();
    let responses = decode_all_messages(&output_bytes);
    let by_id = |req_id: i64| -> &Value {
        responses.iter().find(|m| m.get("id") == Some(&json!(req_id))).unwrap()
    };

    // 2. Symbol-exact rename on `title`: exactly 2 edits in `.ts` (line 14 decl + line 15 `this.title`), 0 on comment/string!
    let ts_edits = by_id(2)["result"]["changes"][&ts_uri].as_array().unwrap();
    assert_eq!(ts_edits.len(), 2, "must only rename real AST identifiers, got {ts_edits:?}");
    assert!(ts_edits.iter().all(|e| e["range"]["start"]["line"].as_u64().unwrap() >= 14));
    assert_eq!(by_id(2)["result"]["changes"][&html_uri].as_array().unwrap().len(), 2);

    // 3. Aliased `[cardLabel]` rename updates `@Input('cardLabel')` literal in `badge.component.ts` + `[cardLabel]` in `.html`!
    let alias_changes = by_id(3)["result"]["changes"].as_object().unwrap();
    assert_eq!(alias_changes[&badge_uri].as_array().unwrap().len(), 1);
    assert_eq!(alias_changes[&html_uri].as_array().unwrap().len(), 1);

    // 4. `<app-badge>` selector rename updates `selector: 'app-badge'` + BOTH `<app-badge` and `</app-badge>`!
    let sel_changes = by_id(4)["result"]["changes"].as_object().unwrap();
    assert_eq!(sel_changes[&badge_uri].as_array().unwrap().len(), 1);
    assert_eq!(sel_changes[&html_uri].as_array().unwrap().len(), 2);

    // 5. `| shout` pipe rename updates `@Pipe({ name: 'shout' })` + `| shout`!
    let pipe_changes = by_id(5)["result"]["changes"].as_object().unwrap();
    assert_eq!(pipe_changes[&pipe_uri].as_array().unwrap().len(), 1);
    assert_eq!(pipe_changes[&html_uri].as_array().unwrap().len(), 1);

    // 6. Local `#boxRef` rename updates `#boxRef` + `boxRef.id`!
    assert_eq!(by_id(6)["result"]["changes"][&html_uri].as_array().unwrap().len(), 2);

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_all_five_codefixes_and_signal_input_and_query_refactorings() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-fixes-refactors-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&core_dir).unwrap();
    fs::write(core_dir.join("package.json"), r#"{"name":"@angular/core","version":"21.0.0","types":"./index.d.ts"}"#).unwrap();
    fs::write(core_dir.join("index.d.ts"), ngrs_ngtsc::core::DEFAULT_ANGULAR_CORE_DTS).unwrap();

    fs::write(
        tmp_dir.join("tsconfig.app.json"),
        r#"{
  "compilerOptions": { "target": "ES2022", "module": "ES2022", "moduleResolution": "bundler", "experimentalDecorators": true },
  "angularCompilerOptions": { "strictTemplates": true },
  "files": ["src/unused.directive.ts", "src/req-card.component.ts", "src/app.component.ts"]
}"#,
    )
    .unwrap();

    fs::write(
        src_dir.join("unused.directive.ts"),
        "import { Directive } from '@angular/core';\n@Directive({ selector: '[appUnused]', standalone: true })\nexport class UnusedDirective {}\n",
    )
    .unwrap();

    fs::write(
        src_dir.join("req-card.component.ts"),
        "import { Component, Input } from '@angular/core';\n@Component({ selector: 'app-req-card', standalone: true, template: `` })\nexport class ReqCardComponent {\n  @Input({ required: true }) cardId!: string;\n}\n",
    )
    .unwrap();

    let app_ts = src_dir.join("app.component.ts");
    let app_html = src_dir.join("app.component.html");
    let app_ts_text = concat!(
        "import { Component, Input, ViewChild } from '@angular/core';\n",
        "import { UnusedDirective } from './unused.directive';\n",
        "import { ReqCardComponent } from './req-card.component';\n\n",
        "@Component({\n",
        "  selector: 'app-root',\n",
        "  standalone: true,\n",
        "  imports: [UnusedDirective, ReqCardComponent],\n",
        "  templateUrl: './app.component.html',\n",
        "})\n",
        "export class AppComponent {\n",
        "  @Input() headerText: string = 'Hi';\n",
        "  @ViewChild('saveBtn') saveBtn?: any;\n",
        "  title = 'Main';\n",
        "  logHeader(): string { return this.headerText; }\n",
        "  focusBtn(): any { return this.saveBtn; }\n",
        "}\n"
    );
    fs::write(&app_ts, app_ts_text).unwrap();

    let app_html_text = concat!(
        "<input ([value])=\"title\" />\n",
        "{{ titl }} {{ headerText }}\n",
        "<button #saveBtn (click)=\"onSaveClick($event)\"></button>\n",
        "<app-req-card></app-req-card>\n"
    );
    fs::write(&app_html, app_html_text).unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&app_html.to_string_lossy());
    let ts_uri = fs_path_to_uri(&app_ts.to_string_lossy());

    let input_bytes = encode_messages(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": root_uri, "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": app_html_text } }
        }),
        // 2. CodeFix #2: `NG8101` banana-in-box (`([value])` -> `[(value)]`)
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": html_uri },
                "range": { "start": { "line": 0, "character": 7 }, "end": { "line": 0, "character": 24 } },
                "context": {
                    "diagnostics": [{
                        "code": "NG8101",
                        "message": "In the two-way binding syntax the parentheses should be inside the brackets",
                        "range": { "start": { "line": 0, "character": 7 }, "end": { "line": 0, "character": 24 } }
                    }]
                }
            }
        }),
        // 3. CodeFix #3A: `TS2551` spelling suggestion (`titl` -> `title`) + declare property/signal
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": html_uri },
                "range": { "start": { "line": 1, "character": 3 }, "end": { "line": 1, "character": 7 } },
                "context": {
                    "diagnostics": [{
                        "code": "TS2551",
                        "message": "Property 'titl' does not exist on type 'AppComponent'.",
                        "range": { "start": { "line": 1, "character": 3 }, "end": { "line": 1, "character": 7 } }
                    }]
                }
            }
        }),
        // 4. CodeFix #3B: `TS2339` declare missing method `onSaveClick($event: Event): void`
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": html_uri },
                "range": { "start": { "line": 2, "character": 26 }, "end": { "line": 2, "character": 37 } },
                "context": {
                    "diagnostics": [{
                        "code": "TS2339",
                        "message": "Property 'onSaveClick' does not exist on type 'AppComponent'.",
                        "range": { "start": { "line": 2, "character": 26 }, "end": { "line": 2, "character": 37 } }
                    }]
                }
            }
        }),
        // 5. CodeFix #4: `NG8008` add missing required input `[cardId]=""`
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": html_uri },
                "range": { "start": { "line": 3, "character": 1 }, "end": { "line": 3, "character": 13 } },
                "context": {
                    "diagnostics": [{
                        "code": "NG8008",
                        "message": "Required input 'cardId' from component ReqCardComponent must be specified.",
                        "range": { "start": { "line": 3, "character": 1 }, "end": { "line": 3, "character": 13 } }
                    }]
                }
            }
        }),
        // 6. CodeFix #5: `NG8113` remove unused standalone import `UnusedDirective` (line 7, char 13 in `app.component.ts`)
        json!({
            "jsonrpc": "2.0", "id": 6, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": ts_uri },
                "range": { "start": { "line": 7, "character": 13 }, "end": { "line": 7, "character": 27 } },
                "context": {
                    "diagnostics": [{
                        "code": "NG8113",
                        "message": "UnusedDirective is not used within the template of AppComponent",
                        "range": { "start": { "line": 7, "character": 13 }, "end": { "line": 7, "character": 27 } }
                    }]
                }
            }
        }),
        // 7. Refactoring #1: Convert `@Input() headerText` (line 11, char 12) -> Signal `input<string>('Hi')` + `this.headerText()` + `{{ headerText() }}`!
        json!({
            "jsonrpc": "2.0", "id": 7, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": ts_uri },
                "range": { "start": { "line": 11, "character": 12 }, "end": { "line": 11, "character": 12 } },
                "context": { "diagnostics": [], "only": ["refactor.rewrite"] }
            }
        }),
        // 8. Refactoring #2: Convert `@ViewChild('saveBtn') saveBtn` (line 12, char 25) -> Signal `viewChild<any>('saveBtn')` + `this.saveBtn()`!
        json!({
            "jsonrpc": "2.0", "id": 8, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": ts_uri },
                "range": { "start": { "line": 12, "character": 25 }, "end": { "line": 12, "character": 25 } },
                "context": { "diagnostics": [], "only": ["refactor.rewrite"] }
            }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);

    let mut reader = Cursor::new(input_bytes);
    let mut output_bytes = Vec::new();
    AngularLanguageServer::new().run_stdio(&mut reader, &mut output_bytes).unwrap();
    let responses = decode_all_messages(&output_bytes);
    let by_id = |req_id: i64| -> &Value {
        responses.iter().find(|m| m.get("id") == Some(&json!(req_id))).unwrap()
    };

    // NG8101 banana-in-box
    let banana_fix = &by_id(2)["result"][0];
    assert_eq!(banana_fix["edit"]["changes"][&html_uri][0]["newText"], "[(value)]");

    // TS2551 spelling + property/signal declaration
    let ts2551_titles: Vec<&str> = by_id(3)["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["title"].as_str())
        .collect();
    assert!(ts2551_titles.contains(&"Change spelling to 'title'"), "got {ts2551_titles:?}");
    assert!(ts2551_titles.iter().any(|t| t.contains("Declare property 'titl'")));
    assert!(ts2551_titles.iter().any(|t| t.contains("Declare signal 'titl'")));

    // TS2339 missing method with `$event: Event`
    let method_fix = &by_id(4)["result"][0];
    let method_text = method_fix["edit"]["changes"][&ts_uri][0]["newText"].as_str().unwrap_or("");
    assert!(method_text.contains("onSaveClick($event: Event): void"), "method_text={method_text}");

    // NG8008 missing required inputs
    let req_fix = &by_id(5)["result"][0];
    assert_eq!(req_fix["edit"]["changes"][&html_uri][0]["newText"], " [cardId]=\"\"");

    // NG8113 remove unused standalone import
    let unused_fix = &by_id(6)["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["title"] == "Remove unused import 'UnusedDirective'")
        .expect("NG8113 fix");
    let unused_ts_edits = unused_fix["edit"]["changes"][&ts_uri].as_array().unwrap();
    assert!(unused_ts_edits.iter().any(|e| e["newText"] == "[ReqCardComponent]"), "edits={unused_ts_edits:?}");

    // Refactoring #1: `@Input() headerText` -> `readonly headerText = input<string>('Hi');` + `()` in `.ts` and `.html`!
    let sig_inp_action = by_id(7)["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["data"]["refactorId"] == "convert-field-to-signal-input")
        .expect("expected convert-field-to-signal-input refactoring");
    let sig_inp_ts_edits = sig_inp_action["edit"]["changes"][&ts_uri].as_array().unwrap();
    assert!(sig_inp_ts_edits.iter().any(|e| e["newText"] == "readonly headerText = input<string>('Hi');"), "ts_edits={sig_inp_ts_edits:?}");
    assert!(sig_inp_ts_edits.iter().any(|e| e["newText"] == "()"), "expected this.headerText() call edit");
    let sig_inp_html_edits = sig_inp_action["edit"]["changes"][&html_uri].as_array().unwrap();
    assert!(sig_inp_html_edits.iter().any(|e| e["newText"] == "()"), "expected {{ headerText() }} template edit");

    // Refactoring #2: `@ViewChild('saveBtn') saveBtn` -> `readonly saveBtn = viewChild<any>('saveBtn');` + `this.saveBtn()`!
    let sig_query_action = by_id(8)["result"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["data"]["refactorId"] == "convert-field-to-signal-query")
        .expect("expected convert-field-to-signal-query refactoring");
    let sig_q_ts_edits = sig_query_action["edit"]["changes"][&ts_uri].as_array().unwrap();
    assert!(sig_q_ts_edits.iter().any(|e| e["newText"] == "readonly saveBtn = viewChild<any>('saveBtn');"), "q_edits={sig_q_ts_edits:?}");
    assert!(sig_q_ts_edits.iter().any(|e| e["newText"] == "()"), "expected this.saveBtn() call edit");

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_monorepo_evicts_lru_inactive_subprojects_while_pinning_open_overlays() {
    use ngrs_ngtsc::lsp::overlay_fs::OverlayFileSystem;
    use ngrs_ngtsc::lsp::session::LspWorkspaceSession;
    use serde_json::json;

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-lru-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    fs::create_dir_all(&core_dir).unwrap();
    fs::write(
        core_dir.join("package.json"),
        r#"{"name":"@angular/core","version":"21.0.0","types":"./index.d.ts"}"#,
    )
    .unwrap();
    fs::write(
        core_dir.join("index.d.ts"),
        "export declare function Component(m: any): ClassDecorator;\n",
    )
    .unwrap();

    for name in ["app-a", "app-b", "app-c", "app-d"] {
        let pdir = tmp_dir.join("apps").join(name);
        fs::create_dir_all(pdir.join("src")).unwrap();
        fs::write(
            pdir.join("tsconfig.app.json"),
            r#"{"compilerOptions":{"target":"ES2022","module":"ES2022","moduleResolution":"bundler","experimentalDecorators":true},"files":["src/app.ts"]}"#,
        )
        .unwrap();
        fs::write(
            pdir.join("src/app.ts"),
            format!(
                "import {{ Component }} from '@angular/core';\n@Component({{ selector: '{name}-root', standalone: true, template: '<div>{name}</div>' }})\nexport class AppComp {{}}\n"
            ),
        )
        .unwrap();
    }

    let overlay_fs = Arc::new(OverlayFileSystem::new());
    let mut session = LspWorkspaceSession::new(overlay_fs.clone());
    session.set_workspace_root(tmp_dir.clone());
    session.update_config(&json!({ "ngrs": { "lsp": { "maxActiveProjects": 2 } } }));

    let file_a = tmp_dir.join("apps/app-a/src/app.ts");
    let file_b = tmp_dir.join("apps/app-b/src/app.ts");
    let file_c = tmp_dir.join("apps/app-c/src/app.ts");
    let file_d = tmp_dir.join("apps/app-d/src/app.ts");

    overlay_fs.set_overlay(
        &file_a.to_string_lossy(),
        fs::read_to_string(&file_a).unwrap(),
    );

    let _ = session.check_file(&file_a.to_string_lossy());
    assert_eq!(session.active_project_count(), 1);

    let _ = session.check_file(&file_b.to_string_lossy());
    assert_eq!(session.active_project_count(), 2);

    let _ = session.check_file(&file_c.to_string_lossy());
    assert_eq!(session.active_project_count(), 2);

    let _ = session.check_file(&file_d.to_string_lossy());
    assert_eq!(session.active_project_count(), 2);

    overlay_fs.remove_overlay(&file_a.to_string_lossy());
    session.update_config(&json!({ "ngrs": { "lsp": { "maxActiveProjects": 1 } } }));
    assert_eq!(session.active_project_count(), 1);

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_request_coalescing_cancellation_inline_lint_quickfixes_formatting_and_document_highlight() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-allinone-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&core_dir).unwrap();

    fs::write(
        core_dir.join("package.json"),
        r#"{"name":"@angular/core","version":"21.0.0","types":"./index.d.ts"}"#,
    )
    .unwrap();
    fs::write(
        core_dir.join("index.d.ts"),
        "export enum ChangeDetectionStrategy { OnPush = 0, Default = 1 }\nexport interface Component { selector?: string; standalone?: boolean; changeDetection?: ChangeDetectionStrategy; template?: string; templateUrl?: string; }\nexport declare function Component(m: Component): ClassDecorator;\n",
    )
    .unwrap();
    fs::write(
        tmp_dir.join("tsconfig.app.json"),
        r#"{"compilerOptions":{"target":"ES2022","module":"ES2022","moduleResolution":"bundler","experimentalDecorators":true},"angularCompilerOptions":{"strictTemplates":true},"files":["src/app.component.ts"]}"#,
    )
    .unwrap();

    let ts_path = src_dir.join("app.component.ts");
    let html_path = src_dir.join("app.component.html");
    fs::write(
        &ts_path,
        "import { Component } from '@angular/core';\n@Component({ selector: 'app-root', standalone: true, templateUrl: './app.component.html' })\nexport class AppComponent {\n  count = 1;\n}\n",
    )
    .unwrap();
    let initial_html = "<div>{{ count }}</div>\n";
    fs::write(&html_path, initial_html).unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&html_path.to_string_lossy());
    let final_burst_html =
        "@if(count > 0){<img src=\"/hero.png\"><app-box></app-box><span>{{ count }}</span>}\n";

    let input_bytes = encode_messages(&[
        json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "rootUri": root_uri,
                "initializationOptions": { "lint": true, "format": true },
                "capabilities": {}
            }
        }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": {
                "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": initial_html }
            }
        }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didChange",
            "params": { "textDocument": { "uri": html_uri, "version": 2 }, "contentChanges": [{ "text": "<div>{{ count }} a</div>\n" }] }
        }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didChange",
            "params": { "textDocument": { "uri": html_uri, "version": 3 }, "contentChanges": [{ "text": "<div>{{ count }} ab</div>\n" }] }
        }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didChange",
            "params": { "textDocument": { "uri": html_uri, "version": 4 }, "contentChanges": [{ "text": final_burst_html }] }
        }),
        json!({
            "jsonrpc": "2.0", "id": 50, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 5 } }
        }),
        json!({
            "jsonrpc": "2.0", "method": "$/cancelRequest",
            "params": { "id": 50 }
        }),
        json!({
            "jsonrpc": "2.0", "id": 51, "method": "textDocument/documentHighlight",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 5 } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 52, "method": "textDocument/formatting",
            "params": {
                "textDocument": { "uri": html_uri },
                "options": { "tabSize": 2, "insertSpaces": true }
            }
        }),
        json!({
            "jsonrpc": "2.0", "id": 53, "method": "textDocument/codeAction",
            "params": {
                "textDocument": { "uri": html_uri },
                "range": { "start": { "line": 0, "character": 15 }, "end": { "line": 0, "character": 35 } },
                "context": {
                    "only": ["quickfix", "source.fixAll"],
                    "diagnostics": [{
                        "range": { "start": { "line": 0, "character": 15 }, "end": { "line": 0, "character": 31 } },
                        "severity": 1,
                        "code": "@angular-eslint/template/alt-text",
                        "source": "ngrs-lint",
                        "message": "<img> elements must have an alt attribute."
                    }]
                }
            }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);

    let mut reader = Cursor::new(input_bytes);
    let mut output_bytes = Vec::new();
    AngularLanguageServer::new()
        .run_stdio(&mut reader, &mut output_bytes)
        .unwrap();
    let responses = decode_all_messages(&output_bytes);

    let init_resp = responses.iter().find(|m| m.get("id") == Some(&json!(1))).unwrap();
    assert_eq!(init_resp["result"]["capabilities"]["documentFormattingProvider"], json!(true));
    assert_eq!(init_resp["result"]["capabilities"]["documentHighlightProvider"], json!(true));

    let cancelled_resp = responses.iter().find(|m| m.get("id") == Some(&json!(50))).unwrap();
    assert_eq!(cancelled_resp["error"]["code"], json!(-32800));

    let html_diag_msgs: Vec<&Value> = responses
        .iter()
        .filter(|m| {
            m.get("method") == Some(&json!("textDocument/publishDiagnostics"))
                && m["params"]["uri"] == json!(html_uri)
        })
        .collect();
    assert_eq!(
        html_diag_msgs.len(),
        2,
        "Expected 1 didOpen + 1 coalesced didChange publishDiagnostics, got {}: {html_diag_msgs:#?}",
        html_diag_msgs.len()
    );
    let burst_diags = html_diag_msgs[1]["params"]["diagnostics"].as_array().unwrap();
    assert!(
        burst_diags.iter().any(|d| d["source"] == json!("ngrs-lint") && d["code"] == json!("@angular-eslint/template/alt-text")),
        "Expected real-time ngrs-lint alt-text diagnostic in: {burst_diags:#?}"
    );

    let hl_resp = responses.iter().find(|m| m.get("id") == Some(&json!(51))).unwrap();
    let hl_arr = hl_resp["result"].as_array().unwrap();
    assert_eq!(hl_arr.len(), 2, "Expected 2 document highlights for `count`, got: {hl_arr:#?}");

    let fmt_resp = responses.iter().find(|m| m.get("id") == Some(&json!(52))).unwrap();
    let fmt_edits = fmt_resp["result"].as_array().unwrap();
    assert_eq!(fmt_edits.len(), 1);
    let formatted_new_text = fmt_edits[0]["newText"].as_str().unwrap();
    assert!(formatted_new_text.contains("@if (count > 0) {\n  <img src=\"/hero.png\">\n  <app-box></app-box>\n  <span>{{ count }}</span>\n}\n"));

    let ca_resp = responses.iter().find(|m| m.get("id") == Some(&json!(53))).unwrap();
    let ca_arr = ca_resp["result"].as_array().unwrap();
    assert!(
        ca_arr.iter().any(|a| a["kind"] == json!("quickfix") && a["title"].as_str().unwrap_or("").contains("alt-text")),
        "Expected quickfix for alt-text, got: {ca_arr:#?}"
    );
    assert!(
        ca_arr.iter().any(|a| a["kind"] == json!("source.fixAll")),
        "Expected source.fixAll action, got: {ca_arr:#?}"
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_solution_tsconfig_references_spec_routing_watched_files_and_selectorless() {
    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-monorepo-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&core_dir).unwrap();

    fs::write(
        core_dir.join("package.json"),
        r#"{"name":"@angular/core","version":"21.0.0","typings":"index.d.ts"}"#,
    )
    .unwrap();
    fs::write(
        core_dir.join("index.d.ts"),
        r#"
        export declare function Component(meta: any): any;
        export type ɵɵComponentDeclaration<T, S, E, I, O, Q, N, St, H> = unknown;
        export type ɵɵFactoryDeclaration<T, C> = unknown;
        "#,
    )
    .unwrap();

    // Solution-style `tsconfig.json` with `files: []` and `references`
    fs::write(
        tmp_dir.join("tsconfig.json"),
        r#"{
          "files": [],
          "references": [
            { "path": "./tsconfig.app.json" },
            { "path": "./tsconfig.spec.json" }
          ]
        }"#,
    )
    .unwrap();
    fs::write(
        tmp_dir.join("tsconfig.app.json"),
        r#"{
          "compilerOptions": {
            "target": "ES2022",
            "module": "ES2022",
            "moduleResolution": "bundler",
            "strict": true,
            "experimentalDecorators": true
          },
          "angularCompilerOptions": { "strictTemplates": true },
          "include": ["src/**/*.ts"],
          "exclude": ["src/**/*.spec.ts", "src/test-globals.d.ts"]
        }"#,
    )
    .unwrap();
    fs::write(
        tmp_dir.join("tsconfig.spec.json"),
        r#"{
          "compilerOptions": {
            "target": "ES2022",
            "module": "ES2022",
            "moduleResolution": "bundler",
            "strict": true,
            "experimentalDecorators": true
          },
          "angularCompilerOptions": { "strictTemplates": true },
          "include": ["src/**/*.spec.ts", "src/test-globals.d.ts"]
        }"#,
    )
    .unwrap();

    fs::write(
        src_dir.join("test-globals.d.ts"),
        "declare function describe(name: string, fn: () => void): void;\ndeclare function it(name: string, fn: () => void): void;\n",
    )
    .unwrap();

    // Selectorless standalone component (no `selector` property!)
    fs::write(
        src_dir.join("selectorless-card.component.ts"),
        r#"
        import { Component } from '@angular/core';
        @Component({ standalone: true, template: '<section>Card</section>' })
        export class SelectorlessCard {}
        "#,
    )
    .unwrap();

    let app_ts = src_dir.join("app.component.ts");
    let app_html = src_dir.join("app.component.html");
    let spec_ts = src_dir.join("app.component.spec.ts");
    let deleted_ts = src_dir.join("ephemeral.ts");

    fs::write(
        &app_ts,
        r#"
        import { Component } from '@angular/core';
        @Component({
            selector: 'app-root',
            standalone: true,
            templateUrl: './app.component.html'
        })
        export class AppComponent {
            greeting = 'Hello';
        }
        "#,
    )
    .unwrap();
    let app_html_text = "<h1>{{ greeting }}</h1>\n<Sel";
    fs::write(&app_html, app_html_text).unwrap();

    let spec_ts_text = r#"
        describe('AppComponent spec', () => {
            it('works with tsconfig.spec.json globals', () => {});
        });
    "#;
    fs::write(&spec_ts, spec_ts_text).unwrap();
    fs::write(&deleted_ts, "export const x: number = 'broken';\n").unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&app_html.to_string_lossy());
    let ts_uri = fs_path_to_uri(&app_ts.to_string_lossy());
    let spec_uri = fs_path_to_uri(&spec_ts.to_string_lossy());
    let deleted_uri = fs_path_to_uri(&deleted_ts.to_string_lossy());

    let mut server = AngularLanguageServer::new();

    // Phase 1: open `spec.ts` (routed to `tsconfig.spec.json`) + `app.component.html` (routed to `tsconfig.app.json`) + Selectorless completion
    let phase1 = encode_messages(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": root_uri, "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": spec_uri, "languageId": "typescript", "version": 1, "text": spec_ts_text } }
        }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": app_html_text } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 10, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 1, "character": 4 } }
        }),
    ]);
    let mut out1 = Vec::new();
    server.run_stdio(&mut Cursor::new(phase1), &mut out1).unwrap();
    let msgs1 = decode_all_messages(&out1);

    // 1. Verify `app.component.spec.ts` had ZERO errors because `describe`/`it` came from `tsconfig.spec.json`!
    let spec_diag_msg = msgs1
        .iter()
        .find(|m| {
            m.get("method") == Some(&json!("textDocument/publishDiagnostics"))
                && m["params"]["uri"] == json!(spec_uri)
        })
        .expect("expected publishDiagnostics for spec.ts");
    let spec_diags = spec_diag_msg["params"]["diagnostics"].as_array().unwrap();
    assert!(
        spec_diags.is_empty(),
        "Expected 0 diagnostics on spec.ts via tsconfig.spec.json routing, got: {spec_diags:#?}"
    );

    // 2. Verify Selectorless `<SelectorlessCard>` tag completion with auto-import `data`!
    let comp_resp = msgs1.iter().find(|m| m.get("id") == Some(&json!(10))).unwrap();
    let comp_items = comp_resp["result"].as_array().unwrap();
    let selectorless_item = comp_items
        .iter()
        .find(|item| item["label"] == json!("SelectorlessCard"))
        .expect("Expected SelectorlessCard PascalCase tag completion");
    assert!(
        selectorless_item["data"].is_object(),
        "Expected auto-import data on SelectorlessCard: {selectorless_item:#?}"
    );

    // Phase 2: mutate `app.component.ts` ON DISK (removing `greeting`!) & delete `ephemeral.ts`, then notify `workspace/didChangeWatchedFiles`
    fs::write(
        &app_ts,
        r#"
        import { Component } from '@angular/core';
        @Component({
            selector: 'app-root',
            standalone: true,
            templateUrl: './app.component.html'
        })
        export class AppComponent {
            renamedProp = 'Hello';
        }
        "#,
    )
    .unwrap();
    let _ = fs::remove_file(&deleted_ts);

    let phase2 = encode_messages(&[
        json!({
            "jsonrpc": "2.0",
            "method": "workspace/didChangeWatchedFiles",
            "params": {
                "changes": [
                    { "uri": ts_uri, "type": 2 },
                    { "uri": deleted_uri, "type": 3 }
                ]
            }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);
    let mut out2 = Vec::new();
    server.run_stdio(&mut Cursor::new(phase2), &mut out2).unwrap();
    let msgs2 = decode_all_messages(&out2);

    // 3. Verify deleted file diagnostics cleared (`diagnostics: []`)
    let del_diag_msg = msgs2
        .iter()
        .find(|m| {
            m.get("method") == Some(&json!("textDocument/publishDiagnostics"))
                && m["params"]["uri"] == json!(deleted_uri)
        })
        .expect("expected publishDiagnostics clear for deleted file");
    assert_eq!(del_diag_msg["params"]["diagnostics"], json!([]));

    // 4. Verify open `app.component.html` automatically received updated TCB diagnostic for missing `greeting`!
    let refreshed_html_diags: Vec<&Value> = msgs2
        .iter()
        .filter(|m| {
            m.get("method") == Some(&json!("textDocument/publishDiagnostics"))
                && m["params"]["uri"] == json!(html_uri)
        })
        .collect();
    assert!(!refreshed_html_diags.is_empty(), "Expected republished diagnostics on open html buffer");
    let latest_html_diags = refreshed_html_diags.last().unwrap()["params"]["diagnostics"]
        .as_array()
        .unwrap();
    assert!(
        latest_html_diags
            .iter()
            .any(|d| d["message"].as_str().unwrap_or("").contains("greeting")),
        "Expected TCB diagnostic mentioning missing `greeting` after external disk change, got: {latest_html_diags:#?}"
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_multi_attribute_selector_completions() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-multi-attr-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    fs::create_dir_all(&src_dir).unwrap();
    fs::write(
        tmp_dir.join("tsconfig.json"),
        r#"{ "compilerOptions": { "target": "ES2022", "module": "ES2022" } }"#,
    )
    .unwrap();

    let dir_ts = src_dir.join("multi-attr.directive.ts");
    fs::write(
        &dir_ts,
        r#"
        import { Directive, Input } from '@angular/core';
        @Directive({
            selector: '[foo][bar]',
            standalone: true,
        })
        export class MultiAttrDirective {
            @Input() bar = '';
        }
        "#,
    )
    .unwrap();

    let app_ts = src_dir.join("app.component.ts");
    let app_html = src_dir.join("app.component.html");
    fs::write(
        &app_ts,
        r#"
        import { Component } from '@angular/core';
        import { MultiAttrDirective } from './multi-attr.directive';
        @Component({
            selector: 'app-root',
            standalone: true,
            imports: [MultiAttrDirective],
            templateUrl: './app.component.html',
        })
        export class AppComponent {}
        "#,
    )
    .unwrap();

    let html_text = "<div foo ></div>\n";
    fs::write(&app_html, html_text).unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&app_html.to_string_lossy());

    let input_bytes = encode_messages(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": root_uri, "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": html_text } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 9 } }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);

    let mut reader = Cursor::new(input_bytes);
    let mut output_bytes = Vec::new();
    AngularLanguageServer::new().run_stdio(&mut reader, &mut output_bytes).unwrap();
    let responses = decode_all_messages(&output_bytes);
    let comp_resp = responses.iter().find(|m| m.get("id") == Some(&json!(2))).unwrap();
    let items = comp_resp["result"].as_array().unwrap();
    let labels: Vec<&str> = items.iter().filter_map(|i| i["label"].as_str()).collect();
    assert!(
        labels.contains(&"bar") || labels.contains(&"[bar]"),
        "Expected `[foo][bar]` attribute completion (`bar` or `[bar]`) on `<div foo >`, got: {labels:?}"
    );

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_smart_selection_ranges_outlining_spans_and_pipe_completions() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-smart-sel-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&core_dir).unwrap();

    fs::write(
        core_dir.join("package.json"),
        r#"{"name":"@angular/core","version":"21.0.0","types":"./index.d.ts"}"#,
    )
    .unwrap();
    fs::write(core_dir.join("index.d.ts"), ngrs_ngtsc::core::DEFAULT_ANGULAR_CORE_DTS).unwrap();

    fs::write(
        tmp_dir.join("tsconfig.app.json"),
        r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true
  },
  "files": ["src/shout.pipe.ts", "src/app.component.ts"]
}"#,
    )
    .unwrap();

    let pipe_ts = src_dir.join("shout.pipe.ts");
    fs::write(
        &pipe_ts,
        "import { Pipe } from '@angular/core';\n@Pipe({ name: 'shout', standalone: true })\nexport class ShoutPipe {\n  transform(v: string): string { return v.toUpperCase(); }\n}\n",
    )
    .unwrap();

    let app_ts = src_dir.join("app.component.ts");
    let app_html = src_dir.join("app.component.html");
    fs::write(
        &app_ts,
        "import { Component } from '@angular/core';\nimport { ShoutPipe } from './shout.pipe';\n@Component({\n  selector: 'app-root',\n  standalone: true,\n  imports: [ShoutPipe],\n  templateUrl: './app.component.html',\n})\nexport class AppComponent {\n  show = true;\n  name = 'Ada';\n}\n",
    )
    .unwrap();

    let html_text = concat!(
        "<div>@if (show) {<span>{{ name | sh }}</span>}</div>\n",
        "@switch (name) {\n",
        "  @case ('Ada') {\n",
        "    <p>Matched</p>\n",
        "  }\n",
        "}\n"
    );
    fs::write(&app_html, html_text).unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&app_html.to_string_lossy());

    let input_bytes = encode_messages(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": root_uri, "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": html_text } }
        }),
        // 2. `textDocument/selectionRange` (`smart_selection_spec.ts`) on `name` (line 0, char 27)
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "textDocument/selectionRange",
            "params": {
                "textDocument": { "uri": html_uri },
                "positions": [{ "line": 0, "character": 27 }]
            }
        }),
        // 3. Pipe completion after `| sh` (line 0, char 35)
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/completion",
            "params": {
                "textDocument": { "uri": html_uri },
                "position": { "line": 0, "character": 35 }
            }
        }),
        // 4. Outlining / folding spans (`get_outlining_spans_spec.ts`) for `@switch` + `@case`
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "textDocument/foldingRange",
            "params": { "textDocument": { "uri": html_uri } }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);

    let mut reader = Cursor::new(input_bytes);
    let mut output_bytes = Vec::new();
    AngularLanguageServer::new().run_stdio(&mut reader, &mut output_bytes).unwrap();
    let responses = decode_all_messages(&output_bytes);
    let by_id = |req_id: i64| -> &Value {
        responses
            .iter()
            .find(|m| m.get("id") == Some(&json!(req_id)))
            .unwrap_or_else(|| panic!("missing response for id={req_id}"))
    };

    assert_eq!(by_id(1)["result"]["capabilities"]["selectionRangeProvider"], true);

    // Walk `SelectionRange.parent` chain and verify strictly widening ranges from `name` -> `<span>` -> `@if` -> `<div>`
    let mut depth = 0usize;
    let mut cur = &by_id(2)["result"][0];
    assert!(cur.is_object(), "expected SelectionRange object, got {cur}");
    while cur.is_object() {
        depth += 1;
        cur = &cur["parent"];
    }
    assert!(depth >= 4, "expected >=4 nested smart selection ranges (`name` -> interpolation -> `<span>` -> `@if` -> `<div>`), got depth={depth}");

    // Pipe completions include `shout`
    let comp_labels: Vec<&str> = by_id(3)["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    assert!(comp_labels.contains(&"shout"), "expected `shout` pipe in completions, got {comp_labels:?}");

    // Folding ranges cover multiline `@switch` and `@case` blocks
    let folds = by_id(4)["result"].as_array().unwrap();
    assert!(folds.iter().any(|f| f["startLine"] == 1 && f["endLine"] == 5), "expected @switch folding span 1..5, got {folds:?}");

    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn lsp_block_keywords_builtin_hover_spans_and_element_tag_directive_matching() {
    set_global_file_system(Arc::new(OsFileSystem::new()));

    let tmp_dir = std::env::temp_dir().join(format!(
        "ngrs-lsp-upstream-ngp-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let src_dir = tmp_dir.join("src");
    let core_dir = tmp_dir.join("node_modules/@angular/core");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&core_dir).unwrap();

    fs::write(
        core_dir.join("package.json"),
        r#"{"name":"@angular/core","version":"21.0.0","types":"./index.d.ts"}"#,
    )
    .unwrap();
    fs::write(core_dir.join("index.d.ts"), ngrs_ngtsc::core::DEFAULT_ANGULAR_CORE_DTS).unwrap();

    fs::write(
        tmp_dir.join("tsconfig.app.json"),
        r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "ES2022",
    "moduleResolution": "bundler",
    "experimentalDecorators": true
  },
  "files": ["src/my-comp.ts", "src/attr-dir.ts", "src/app.component.ts"]
}"#,
    )
    .unwrap();

    let comp_ts = src_dir.join("my-comp.ts");
    fs::write(
        &comp_ts,
        "import { Component } from '@angular/core';\n@Component({ selector: 'my-comp', standalone: true, template: '' })\nexport class MyComp {}\n",
    )
    .unwrap();

    let dir_ts = src_dir.join("attr-dir.ts");
    fs::write(
        &dir_ts,
        "import { Directive } from '@angular/core';\n@Directive({ selector: '[myDir]', standalone: true })\nexport class MyDir {}\n",
    )
    .unwrap();

    let app_ts = src_dir.join("app.component.ts");
    let app_html = src_dir.join("app.component.html");
    fs::write(
        &app_ts,
        "import { Component } from '@angular/core';\nimport { MyComp } from './my-comp';\nimport { MyDir } from './attr-dir';\n@Component({\n  selector: 'app-root',\n  standalone: true,\n  imports: [MyComp, MyDir],\n  templateUrl: './app.component.html',\n})\nexport class AppComponent {\n  title = 'hello';\n}\n",
    )
    .unwrap();

    let html_text = concat!(
        "{{ $any(title) }} {{ $safeNavigationMigration(title) }}\n",
        "<my-comp></my-comp>\n",
        "<div myDir></div>\n",
        "@\n"
    );
    fs::write(&app_html, html_text).unwrap();

    let root_uri = fs_path_to_uri(&tmp_dir.to_string_lossy());
    let html_uri = fs_path_to_uri(&app_html.to_string_lossy());
    let comp_uri = fs_path_to_uri(&comp_ts.to_string_lossy());

    let input_bytes = encode_messages(&[
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "rootUri": root_uri, "capabilities": {} } }),
        json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }),
        json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": { "uri": html_uri, "languageId": "html", "version": 1, "text": html_text } }
        }),
        // 2. `@` completions must include all 13 control-flow block keywords (`@boundary`, `@if`, `@else if`, `@for`, `@switch`, `@case`, `@defer`, `@else`, `@empty`, `@placeholder`, `@error`, `@loading`, `@default`)
        json!({
            "jsonrpc": "2.0", "id": 2, "method": "textDocument/completion",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 3, "character": 1 } }
        }),
        // 3. Hover on `$any(title)` -> `(method) $any` with exact `$any` span (chars 3..7)
        json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/hover",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 4 } }
        }),
        // 4. Hover on `$safeNavigationMigration(title)` -> `(method) $safeNavigationMigration` with exact span (chars 21..45)
        json!({
            "jsonrpc": "2.0", "id": 4, "method": "textDocument/hover",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 0, "character": 25 } }
        }),
        // 5. `<my-comp>` tag (line 1, char 3): references finds `MyComp` selector & prepareRename succeeds with `my-comp`
        json!({
            "jsonrpc": "2.0", "id": 5, "method": "textDocument/references",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 1, "character": 3 }, "context": { "includeDeclaration": true } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 6, "method": "textDocument/prepareRename",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 1, "character": 3 } }
        }),
        // 6. `<div myDir>` plain element tag (line 2, char 2): must NOT match `[myDir]` attribute directive!
        json!({
            "jsonrpc": "2.0", "id": 7, "method": "textDocument/references",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 2 }, "context": { "includeDeclaration": true } }
        }),
        json!({
            "jsonrpc": "2.0", "id": 8, "method": "textDocument/prepareRename",
            "params": { "textDocument": { "uri": html_uri }, "position": { "line": 2, "character": 2 } }
        }),
        json!({ "jsonrpc": "2.0", "id": 99, "method": "shutdown", "params": null }),
        json!({ "jsonrpc": "2.0", "method": "exit", "params": null }),
    ]);

    let mut reader = Cursor::new(input_bytes);
    let mut output_bytes = Vec::new();
    AngularLanguageServer::new().run_stdio(&mut reader, &mut output_bytes).unwrap();
    let responses = decode_all_messages(&output_bytes);
    let by_id = |req_id: i64| -> &Value {
        responses
            .iter()
            .find(|m| m.get("id") == Some(&json!(req_id)))
            .unwrap_or_else(|| panic!("missing response for id={req_id}"))
    };

    let block_labels: Vec<&str> = by_id(2)["result"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["label"].as_str())
        .collect();
    for kw in [
        "@if",
        "@else if",
        "@for",
        "@switch",
        "@case",
        "@defer",
        "@else",
        "@empty",
        "@placeholder",
        "@error",
        "@loading",
        "@default",
        "@boundary",
    ] {
        assert!(
            block_labels.contains(&kw),
            "expected `{kw}` in @ block completions, got {block_labels:?}"
        );
    }

    // Exact identifier hover spans for `$any` and `$safeNavigationMigration`
    let any_hover = &by_id(3)["result"];
    assert!(any_hover["contents"]["value"].as_str().unwrap().contains("(method) $any"));
    assert_eq!(any_hover["range"]["start"]["character"], 3);
    assert_eq!(any_hover["range"]["end"]["character"], 7);

    let safe_hover = &by_id(4)["result"];
    assert!(
        safe_hover["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("(method) $safeNavigationMigration")
    );
    assert_eq!(safe_hover["range"]["start"]["character"], 21);
    assert_eq!(safe_hover["range"]["end"]["character"], 45);

    // `<my-comp>` tag matches `my-comp.ts` selector & can be renamed
    let comp_refs = by_id(5)["result"].as_array().unwrap();
    assert!(
        comp_refs.iter().any(|r| r["uri"] == comp_uri),
        "expected my-comp.ts reference on <my-comp>, got {comp_refs:?}"
    );
    assert_eq!(by_id(6)["result"]["placeholder"], "my-comp");

    // `<div myDir>` plain element tag must NOT match `[myDir]`
    assert_eq!(by_id(7)["result"], json!([]), "plain <div myDir> tag must return no directive references");
    assert_eq!(by_id(8)["result"], Value::Null, "plain <div myDir> tag must not be renameable");

    let _ = fs::remove_dir_all(&tmp_dir);
}
