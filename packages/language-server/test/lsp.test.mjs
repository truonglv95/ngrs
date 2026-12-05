import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const LSP_BIN = path.resolve(__dirname, '..', 'bin', 'ngrs-lsp.mjs');

function encodeRpc(msg) {
  const json = JSON.stringify(msg);
  return `Content-Length: ${Buffer.byteLength(json, 'utf8')}\r\n\r\n${json}`;
}

test('@ngrs/language-server boots Rust LSP over stdio via N-API with zero Cargo', async () => {
  const child = spawn(process.execPath, [LSP_BIN, '--stdio'], {
    stdio: ['pipe', 'pipe', 'pipe'],
  });

  const responses = [];
  let buf = Buffer.alloc(0);

  child.stdout.on('data', (chunk) => {
    buf = Buffer.concat([buf, chunk]);
    while (true) {
      const headerEnd = buf.indexOf('\r\n\r\n');
      if (headerEnd === -1) break;
      const header = buf.subarray(0, headerEnd).toString('utf8');
      const m = /Content-Length:\s*(\d+)/i.exec(header);
      if (!m) break;
      const len = Number(m[1]);
      const bodyStart = headerEnd + 4;
      if (buf.length < bodyStart + len) break;
      const body = buf.subarray(bodyStart, bodyStart + len).toString('utf8');
      buf = buf.subarray(bodyStart + len);
      responses.push(JSON.parse(body));
    }
  });

  child.stdin.write(
    encodeRpc({
      jsonrpc: '2.0',
      id: 1,
      method: 'initialize',
      params: { processId: process.pid, rootUri: null, capabilities: {} },
    }),
  );
  child.stdin.write(encodeRpc({ jsonrpc: '2.0', method: 'initialized', params: {} }));
  child.stdin.write(encodeRpc({ jsonrpc: '2.0', id: 2, method: 'shutdown', params: null }));
  child.stdin.write(encodeRpc({ jsonrpc: '2.0', method: 'exit', params: null }));
  child.stdin.end();

  const exitCode = await new Promise((resolve) => {
    child.on('exit', (code) => resolve(code ?? 0));
  });

  assert.equal(exitCode, 0);
  const initRes = responses.find((r) => r.id === 1);
  assert.ok(initRes?.result?.capabilities?.completionProvider);
  assert.equal(initRes?.result?.serverInfo?.name, 'ngrs-lsp');
});
