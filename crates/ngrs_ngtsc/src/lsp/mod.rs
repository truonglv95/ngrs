//! Full 1:1 Rust-native Angular Language Server (LSP 3.17 over JSON-RPC stdio).
//!
//! Powered in-process by `NgCompiler` + `TemplateTypeCheckerImpl` + `SymbolBuilder` +
//! `CompletionEngine` + `tsrs_checker` (1:1 parity with `@angular/language-service`):
//! - `overlay_fs`: In-memory IDE buffer overlay + exact UTF-16 <-> byte position mapping
//! - `session`: Live `NgCompiler` per `tsconfig` (`IncrementalResource` & `IncrementalTypeScript`) + universal package index
//! - `utils`: `TypeCheckInfo` (`.html` + inline `template` + `host` bindings + `templateUrl`/`styleUrl`), JSDoc, TS types
//! - `template_target`: Full `r3_ast::Node` + `expression_parser::ast::AST` visitor & TCB node mapper
//! - `quick_info`: TCB hover + built-in `@if`/`@for`/`@defer`/`@switch`/`@let` docs + `@deprecated`
//! - `definitions`: `textDocument/definition` + `textDocument/typeDefinition` + `templateUrl`/`styleUrl` navigation
//! - `signature_help`: Overloaded & generic TCB call signature help
//! - `completions` & `attribute_completions`: Deep dotted completions, global & union literal completions,
//!   DOM schema + directive `[input]`/`(output)`/`[(twoWay)]`/`*structural`, pipes, and `completionItem/resolve` auto-imports
//! - `references_rename`: Symbol-exact AST Find All References & Rename (`.ts` <-> `.html`, aliases, selectors, pipes, `#ref`)
//! - `code_actions` & `refactorings`: All 5 upstream CodeFixes (`NG8001`/`NG8002`/`NG8004`, `NG8101`,
//!   `TS2339`/`TS2551`, `NG8008`, `NG8113`) + `NG8109` + `source.fixAll` + all 8 Signal Input & Signal Query refactorings
//! - `editor_features` & `protocol_ext`: Typed Inlay Hints, Semantic Tokens, Document Symbols, Outlining/Folding,
//!   Linked Editing, Smart Selection, CodeLens, and `angular/getTcb` + component/template navigation!

pub mod attribute_completions;
pub mod code_actions;
pub mod completions;
pub mod definitions;
pub mod editor_features;
pub mod hover_definition;
pub mod overlay_fs;
pub mod protocol_ext;
pub mod quick_info;
pub mod refactorings;
pub mod references_rename;
pub mod session;
pub mod signature_help;
pub mod template_target;
pub mod utils;

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use serde_json::{Value, json};

use crate::diagnostics::{
    NgDiagnostic, NgDiagnosticCategory, absolute_error_code_from_diagnostic_code,
};

pub use overlay_fs::{OverlayFileSystem, fs_path_to_uri, uri_to_fs_path};
use overlay_fs::{
    apply_incremental_text_edit, canonical_overlay_key, normalize_key, offset_to_lsp_position,
};
use session::LspWorkspaceSession;

// ============================================================================
// JSON-RPC 2.0 / LSP Framing
// ============================================================================

pub fn read_lsp_message<R: BufRead>(reader: &mut R) -> std::io::Result<Option<Value>> {
    let mut content_length: Option<usize> = None;
    let mut header_line = String::new();
    loop {
        header_line.clear();
        let bytes = reader.read_line(&mut header_line)?;
        if bytes == 0 {
            return Ok(None);
        }
        let trimmed = header_line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some(val) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            content_length = val.trim().parse::<usize>().ok();
        }
    }
    let Some(len) = content_length else {
        return Ok(None);
    };
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    let parsed: Value = serde_json::from_slice(&buf)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    Ok(Some(parsed))
}

pub fn write_lsp_message<W: Write>(writer: &mut W, payload: &Value) -> std::io::Result<()> {
    let body = serde_json::to_string(payload)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()
}

// ============================================================================
// Angular Language Server (LSP 3.17 + Angular Protocol Extensions)
// ============================================================================

pub struct AngularLanguageServer {
    session: LspWorkspaceSession,
    published_uris: HashSet<String>,
    client_uris: HashMap<String, String>,
    shutdown_requested: bool,
}

impl AngularLanguageServer {
    pub fn new() -> Self {
        Self {
            session: LspWorkspaceSession::new(Arc::new(OverlayFileSystem::new())),
            published_uris: HashSet::new(),
            client_uris: HashMap::new(),
            shutdown_requested: false,
        }
    }

    fn remember_client_uri(&mut self, abs_path: &str, client_uri: &str) {
        self.client_uris
            .insert(normalize_key(abs_path), client_uri.to_owned());
        if let Some(canon) = canonical_overlay_key(abs_path) {
            self.client_uris.insert(canon, client_uri.to_owned());
        }
    }

    fn resolve_uri_for_path(&self, path: &str) -> String {
        let norm = normalize_key(path);
        if let Some(u) = self.client_uris.get(&norm) {
            return u.clone();
        }
        if let Some(canon) = canonical_overlay_key(path)
            && let Some(u) = self.client_uris.get(&canon)
        {
            return u.clone();
        }
        fs_path_to_uri(path)
    }

    pub fn run_stdio<R: BufRead + Send, W: Write>(
        &mut self,
        reader: &mut R,
        writer: &mut W,
    ) -> std::io::Result<()> {
        let (tx, rx) = mpsc::channel::<std::io::Result<Option<Value>>>();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                loop {
                    match read_lsp_message(reader) {
                        Ok(Some(msg)) => {
                            if tx.send(Ok(Some(msg))).is_err() {
                                break;
                            }
                        }
                        Ok(None) => {
                            let _ = tx.send(Ok(None));
                            break;
                        }
                        Err(err) => {
                            let _ = tx.send(Err(err));
                            break;
                        }
                    }
                }
            });

            let mut queue: VecDeque<Value> = VecDeque::new();
            let mut cancelled_ids: HashSet<String> = HashSet::new();
            let mut eof = false;

            loop {
                if queue.is_empty() {
                    if eof {
                        break;
                    }
                    match rx.recv() {
                        Ok(Ok(Some(first))) => queue.push_back(first),
                        Ok(Ok(None)) | Err(_) => break,
                        Ok(Err(err)) => return Err(err),
                    }
                }

                // Drain all messages currently waiting in the channel so we can extract
                // `$/cancelRequest` immediately and coalesce consecutive `didChange` bursts!
                while let Ok(next_item) = rx.try_recv() {
                    match next_item {
                        Ok(Some(m)) => queue.push_back(m),
                        Ok(None) => {
                            eof = true;
                            break;
                        }
                        Err(err) => return Err(err),
                    }
                }

                // Hoist any `$/cancelRequest` notifications in the batch immediately
                let mut retained = VecDeque::with_capacity(queue.len());
                while let Some(m) = queue.pop_front() {
                    if m.get("method").and_then(Value::as_str) == Some("$/cancelRequest") {
                        if let Some(cid) = m.get("params").and_then(|p| p.get("id")) {
                            cancelled_ids.insert(canonical_request_id_key(cid));
                        }
                    } else {
                        retained.push_back(m);
                    }
                }
                queue = retained;

                let Some(msg) = queue.pop_front() else {
                    continue;
                };

                let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
                let id = msg.get("id").cloned();
                let params = msg.get("params").cloned().unwrap_or(Value::Null);

                if let Some(ref req_id) = id {
                    let id_key = canonical_request_id_key(req_id);
                    if cancelled_ids.remove(&id_key) {
                        self.reply_cancelled(writer, req_id.clone())?;
                        continue;
                    }
                }

                match method {
                    "initialize" => {
                        if let Some(root_uri) = params.get("rootUri").and_then(Value::as_str)
                            && let Some(p) = uri_to_fs_path(root_uri)
                        {
                            self.session.set_workspace_root(PathBuf::from(p));
                        } else if let Some(root_path) =
                            params.get("rootPath").and_then(Value::as_str)
                        {
                            self.session.set_workspace_root(PathBuf::from(root_path));
                        }
                        if let Some(init_opts) = params.get("initializationOptions") {
                            self.session.update_config(init_opts);
                        }
                        let result = json!({
                            "capabilities": {
                                "textDocumentSync": 2,
                                "hoverProvider": true,
                                "definitionProvider": true,
                                "typeDefinitionProvider": true,
                                "referencesProvider": true,
                                "documentHighlightProvider": true,
                                "documentFormattingProvider": true,
                                "documentRangeFormattingProvider": true,
                                "renameProvider": { "prepareProvider": true },
                                "codeActionProvider": {
                                    "codeActionKinds": [
                                        "quickfix",
                                        "refactor",
                                        "refactor.rewrite",
                                        "source.fixAll"
                                    ],
                                    "resolveProvider": true
                                },
                                "codeLensProvider": { "resolveProvider": false },
                                "documentSymbolProvider": true,
                                "workspaceSymbolProvider": true,
                                "foldingRangeProvider": true,
                                "linkedEditingRangeProvider": true,
                                "inlayHintProvider": true,
                                "selectionRangeProvider": true,
                                "signatureHelpProvider": {
                                    "triggerCharacters": ["(", ","],
                                    "retriggerCharacters": [","]
                                },
                                "completionProvider": {
                                    "resolveProvider": true,
                                    "triggerCharacters": ["@", ".", "<", "[", "(", "|", " ", "/", "'", "\""]
                                },
                                "semanticTokensProvider": {
                                    "legend": {
                                        "tokenTypes": editor_features::SEMANTIC_TOKEN_TYPES,
                                        "tokenModifiers": editor_features::SEMANTIC_TOKEN_MODIFIERS
                                    },
                                    "full": true
                                }
                            },
                            "serverInfo": {
                                "name": "ngrs-lsp",
                                "version": env!("CARGO_PKG_VERSION")
                            }
                        });
                        self.reply(writer, id, result)?;
                    }
                    "initialized" => {}
                    "$/cancelRequest" => {
                        if let Some(cid) = params.get("id") {
                            cancelled_ids.insert(canonical_request_id_key(cid));
                        }
                    }
                    "workspace/didChangeConfiguration" => {
                        if let Some(settings) = params.get("settings") {
                            self.session.update_config(settings);
                        }
                    }
                    "workspace/didChangeWatchedFiles" => {
                        let mut changes: Vec<(String, u64)> = Vec::new();
                        if let Some(arr) = params.get("changes").and_then(Value::as_array) {
                            for item in arr {
                                if let Some(uri) = item.get("uri").and_then(Value::as_str)
                                    && let Some(abs) = uri_to_fs_path(uri)
                                {
                                    let ctype = item
                                        .get("type")
                                        .and_then(Value::as_u64)
                                        .unwrap_or(2);
                                    self.remember_client_uri(&abs, uri);
                                    changes.push((abs, ctype));
                                }
                            }
                        }
                        if !changes.is_empty() {
                            let (to_republish, deleted_to_clear) =
                                self.session.handle_watched_files_changed(&changes);
                            for del_abs in deleted_to_clear {
                                let uri = self.resolve_uri_for_path(&del_abs);
                                self.published_uris.remove(&uri);
                                write_lsp_message(
                                    writer,
                                    &json!({
                                        "jsonrpc": "2.0",
                                        "method": "textDocument/publishDiagnostics",
                                        "params": { "uri": uri, "diagnostics": [] }
                                    }),
                                )?;
                            }
                            for open_abs in to_republish {
                                self.publish_diagnostics_for(&open_abs, writer)?;
                            }
                        }
                    }
                    "shutdown" => {
                        self.shutdown_requested = true;
                        self.reply(writer, id, Value::Null)?;
                    }
                    "exit" => break,
                    "textDocument/didOpen" => {
                        if let Some(td) = params.get("textDocument")
                            && let (Some(uri), Some(text)) = (
                                td.get("uri").and_then(Value::as_str),
                                td.get("text").and_then(Value::as_str),
                            )
                            && let Some(abs) = uri_to_fs_path(uri)
                        {
                            self.remember_client_uri(&abs, uri);
                            self.session.fs.set_overlay(&abs, text.to_owned());
                            self.publish_diagnostics_for(&abs, writer)?;
                        }
                    }
                    "textDocument/didChange" => {
                        let mut dirty_paths: Vec<String> = Vec::new();
                        if let Some(abs) = self.apply_did_change_params(&params) {
                            dirty_paths.push(abs);
                        }

                        // Coalesce consecutive `textDocument/didChange` notifications in the burst
                        // into a single incremental compiler & TCB diagnostic pass!
                        while queue
                            .front()
                            .and_then(|m| m.get("method"))
                            .and_then(Value::as_str)
                            == Some("textDocument/didChange")
                        {
                            let next_change = queue.pop_front().unwrap();
                            let next_params =
                                next_change.get("params").cloned().unwrap_or(Value::Null);
                            if let Some(abs) = self.apply_did_change_params(&next_params)
                                && !dirty_paths.contains(&abs)
                            {
                                dirty_paths.push(abs);
                            }
                        }

                        // Priority fast-path: if interactive latency-sensitive requests (`completion`,
                        // `hover`, `signatureHelp`) are queued right behind the keystroke burst,
                        // service them immediately before emitting background `publishDiagnostics`!
                        while queue.front().is_some_and(is_latency_priority_request) {
                            let prio_msg = queue.pop_front().unwrap();
                            let prio_id = prio_msg.get("id").cloned();
                            if let Some(ref req_id) = prio_id {
                                let id_key = canonical_request_id_key(req_id);
                                if cancelled_ids.remove(&id_key) {
                                    self.reply_cancelled(writer, req_id.clone())?;
                                    continue;
                                }
                            }
                            let prio_method =
                                prio_msg.get("method").and_then(Value::as_str).unwrap_or("");
                            let prio_params =
                                prio_msg.get("params").cloned().unwrap_or(Value::Null);
                            self.dispatch_request_method(prio_method, prio_id, &prio_params, writer)?;
                        }

                        for dirty in dirty_paths {
                            self.publish_diagnostics_for(&dirty, writer)?;
                        }
                    }
                    "textDocument/didSave" => {
                        if let Some(uri) = params
                            .get("textDocument")
                            .and_then(|t| t.get("uri"))
                            .and_then(Value::as_str)
                            && let Some(abs) = uri_to_fs_path(uri)
                        {
                            if let Some(text) = params.get("text").and_then(Value::as_str) {
                                self.session.fs.set_overlay(&abs, text.to_owned());
                            }
                            self.publish_diagnostics_for(&abs, writer)?;
                        }
                    }
                    "textDocument/didClose" => {
                        if let Some(uri) = params
                            .get("textDocument")
                            .and_then(|t| t.get("uri"))
                            .and_then(Value::as_str)
                            && let Some(abs) = uri_to_fs_path(uri)
                        {
                            self.session.fs.remove_overlay(&abs);
                            self.session.prune_inactive_projects();
                        }
                    }
                    other => {
                        self.dispatch_request_method(other, id, &params, writer)?;
                    }
                }
            }
            Ok(())
        })
    }

    fn apply_did_change_params(&mut self, params: &Value) -> Option<String> {
        let uri = params
            .get("textDocument")
            .and_then(|t| t.get("uri"))
            .and_then(Value::as_str)?;
        let changes = params.get("contentChanges").and_then(Value::as_array)?;
        let abs = uri_to_fs_path(uri)?;
        self.remember_client_uri(&abs, uri);
        let mut current = self.session.fs.get_text(&abs).unwrap_or_default();
        for change in changes {
            let Some(new_text) = change.get("text").and_then(Value::as_str) else {
                continue;
            };
            if let Some(range) = change.get("range") {
                let sl = range["start"]["line"].as_u64().unwrap_or(0) as u32;
                let sc = range["start"]["character"].as_u64().unwrap_or(0) as u32;
                let el = range["end"]["line"].as_u64().unwrap_or(0) as u32;
                let ec = range["end"]["character"].as_u64().unwrap_or(0) as u32;
                current = apply_incremental_text_edit(&current, sl, sc, el, ec, new_text);
            } else {
                new_text.clone_into(&mut current);
            }
        }
        self.session.fs.set_overlay(&abs, current);
        Some(abs)
    }

    fn dispatch_request_method<W: Write>(
        &self,
        method: &str,
        id: Option<Value>,
        params: &Value,
        writer: &mut W,
    ) -> std::io::Result<()> {
        match method {
            "textDocument/completion" => {
                let result = completions::handle_completion(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "completionItem/resolve" => {
                let result = completions::handle_completion_resolve(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/hover" => {
                let result = quick_info::handle_hover(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/definition" => {
                let result = definitions::handle_definition(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/typeDefinition" => {
                let result = definitions::handle_type_definition(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/signatureHelp" => {
                let result = signature_help::handle_signature_help(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/references" => {
                let result = references_rename::handle_references(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/documentHighlight" => {
                let result = editor_features::handle_document_highlight(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/formatting" => {
                let result = editor_features::handle_document_formatting(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/rangeFormatting" => {
                let result =
                    editor_features::handle_document_range_formatting(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/prepareRename" => {
                let result = references_rename::handle_prepare_rename(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/rename" => {
                let result = references_rename::handle_rename(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/codeAction" => {
                let result = code_actions::handle_code_action(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "codeAction/resolve" => {
                let result = code_actions::handle_code_action_resolve(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/codeLens" => {
                let result = protocol_ext::handle_code_lens(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/documentSymbol" => {
                let result = editor_features::handle_document_symbols(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/foldingRange" => {
                let result = editor_features::handle_folding_ranges(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/linkedEditingRange" => {
                let result = editor_features::handle_linked_editing_range(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/semanticTokens/full" => {
                let result = editor_features::handle_semantic_tokens(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/inlayHint" => {
                let result = editor_features::handle_inlay_hints(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "textDocument/selectionRange" => {
                let result = editor_features::handle_selection_range(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "angular/getTcb" => {
                let result = protocol_ext::handle_get_tcb(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "angular/getComponentsWithTemplateFile" => {
                let result =
                    protocol_ext::handle_get_components_for_template(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "angular/getTemplateLocationForComponent" => {
                let result =
                    protocol_ext::handle_get_template_for_component(&self.session, params);
                self.reply(writer, id, result)?;
            }
            "workspace/symbol" => {
                let query = params
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_lowercase();
                let mut syms = Vec::new();
                for dir in self.session.scan_workspace_directives() {
                    if query.is_empty()
                        || dir.selector.to_lowercase().contains(&query)
                        || dir.class_name.to_lowercase().contains(&query)
                    {
                        syms.push(json!({
                            "name": format!("{} ({})", dir.class_name, dir.selector),
                            "kind": if dir.is_pipe { 12 } else { 5 },
                            "location": {
                                "uri": fs_path_to_uri(&dir.file_path),
                                "range": {
                                    "start": { "line": dir.line, "character": dir.character },
                                    "end": { "line": dir.line, "character": dir.character + (dir.class_name.len() as u32) }
                                }
                            }
                        }));
                    }
                }
                self.reply(writer, id, json!(syms))?;
            }
            _ => {
                self.reply(writer, id, Value::Null)?;
            }
        }
        Ok(())
    }

    fn reply_cancelled<W: Write>(&self, writer: &mut W, req_id: Value) -> std::io::Result<()> {
        write_lsp_message(
            writer,
            &json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {
                    "code": -32800,
                    "message": "Request cancelled"
                }
            }),
        )
    }

    fn reply<W: Write>(
        &self,
        writer: &mut W,
        id: Option<Value>,
        result: Value,
    ) -> std::io::Result<()> {
        if let Some(req_id) = id {
            write_lsp_message(
                writer,
                &json!({ "jsonrpc": "2.0", "id": req_id, "result": result }),
            )?;
        }
        Ok(())
    }

    fn publish_diagnostics_for<W: Write>(
        &mut self,
        abs_file: &str,
        writer: &mut W,
    ) -> std::io::Result<()> {
        let diagnostics = self.session.check_file(abs_file);
        let mut by_uri: HashMap<String, Vec<Value>> = HashMap::new();
        by_uri.entry(self.resolve_uri_for_path(abs_file)).or_default();

        for diag in &diagnostics {
            if let Some((uri, lsp_diag)) = self.ng_diagnostic_to_lsp(diag) {
                let list = by_uri.entry(uri).or_default();
                if !list.contains(&lsp_diag) {
                    list.push(lsp_diag);
                }
            }
        }

        // Merge real-time `@ngrs/lint` diagnostics when `ngrs.lsp.lint` is enabled!
        let lint_outcome = self.session.lint_file(abs_file, false);
        for ld in &lint_outcome.diagnostics {
            if ld.severity == crate::lint::RuleSeverity::Off {
                continue;
            }
            let uri = self.resolve_uri_for_path(&ld.file);
            let start_line = ld.line.saturating_sub(1);
            let start_col = ld.column.saturating_sub(1);
            let file_text = self
                .session
                .fs
                .get_text(&ld.file)
                .or_else(|| std::fs::read_to_string(&ld.file).ok())
                .unwrap_or_default();
            let line_len = file_text
                .lines()
                .nth(start_line as usize)
                .map_or(start_col + 1, |l| (l.len() as u32).max(start_col + 1));
            let end_col = (start_col + 16).min(line_len).max(start_col + 1);
            let sev_num = match ld.severity {
                crate::lint::RuleSeverity::Error => 1,
                crate::lint::RuleSeverity::Warn => 2,
                crate::lint::RuleSeverity::Off => continue,
            };
            let lsp_diag = json!({
                "range": {
                    "start": { "line": start_line, "character": start_col },
                    "end": { "line": start_line, "character": end_col }
                },
                "severity": sev_num,
                "code": ld.rule,
                "source": "ngrs-lint",
                "message": ld.message
            });
            let list = by_uri.entry(uri).or_default();
            if !list.contains(&lsp_diag) {
                list.push(lsp_diag);
            }
        }

        for prev_uri in self.published_uris.clone() {
            by_uri.entry(prev_uri).or_default();
        }

        for (uri, diags) in by_uri {
            if diags.is_empty() {
                self.published_uris.remove(&uri);
            } else {
                self.published_uris.insert(uri.clone());
            }
            write_lsp_message(
                writer,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "textDocument/publishDiagnostics",
                    "params": {
                        "uri": uri,
                        "diagnostics": diags
                    }
                }),
            )?;
        }
        Ok(())
    }

    fn ng_diagnostic_to_lsp(&self, diag: &NgDiagnostic) -> Option<(String, Value)> {
        let file_name = diag
            .file_name
            .as_deref()
            .or_else(|| diag.file.as_ref().map(|f| f.file_name()))?;
        if file_name.ends_with(".ngtypecheck.ts") {
            return None;
        }
        let text = self.session.fs.get_text(file_name).unwrap_or_default();
        let start_byte = diag.start.unwrap_or(0) as usize;
        let end_byte = start_byte.saturating_add(diag.length.unwrap_or(1).max(1) as usize);
        let (start_line, start_col) = offset_to_lsp_position(&text, start_byte);
        let (end_line, end_col) = offset_to_lsp_position(&text, end_byte);

        let severity = match diag.category {
            NgDiagnosticCategory::Error => 1,
            NgDiagnosticCategory::Warning => 2,
            NgDiagnosticCategory::Message => 3,
            NgDiagnosticCategory::Suggestion => 4,
        };
        let code_str = if diag.code < 0 {
            absolute_error_code_from_diagnostic_code(diag.code)
                .map(|c| format!("NG{c}"))
                .unwrap_or_else(|| format!("NG{}", diag.code.unsigned_abs()))
        } else {
            format!("TS{}", diag.code)
        };

        let mut tags = Vec::new();
        if diag.reports_unnecessary {
            tags.push(1); // DiagnosticTag.Unnecessary
        }
        if diag.reports_deprecated {
            tags.push(2); // DiagnosticTag.Deprecated
        }

        let mut lsp_diag = json!({
            "range": {
                "start": { "line": start_line, "character": start_col },
                "end": { "line": end_line, "character": end_col }
            },
            "severity": severity,
            "code": code_str,
            "source": "ngrs",
            "message": diag.flatten_message()
        });
        if !tags.is_empty() {
            lsp_diag["tags"] = Value::Array(tags.into_iter().map(Value::from).collect());
        }

        Some((self.resolve_uri_for_path(file_name), lsp_diag))
    }
}

impl Default for AngularLanguageServer {
    fn default() -> Self {
        Self::new()
    }
}

/// Entry point for `ngrs lsp` — runs the JSON-RPC 2.0 Angular Language Server over stdio.
pub fn run_lsp_stdio() -> i32 {
    let mut reader = std::io::BufReader::new(std::io::stdin());
    let stdout = std::io::stdout();
    let mut writer = stdout.lock();
    let mut server = AngularLanguageServer::new();
    match server.run_stdio(&mut reader, &mut writer) {
        Ok(()) => 0,
        Err(err) => {
            let _ = writeln!(std::io::stderr(), "ngrs lsp error: {err}");
            1
        }
    }
}

fn canonical_request_id_key(id: &Value) -> String {
    match id {
        Value::Number(n) => format!("n:{n}"),
        Value::String(s) => format!("s:{s}"),
        other => other.to_string(),
    }
}

fn is_latency_priority_request(msg: &Value) -> bool {
    matches!(
        msg.get("method").and_then(Value::as_str),
        Some("textDocument/completion" | "textDocument/hover" | "textDocument/signatureHelp")
    )
}
