import fs from 'node:fs';

export const realpathNative =
  typeof fs.realpathSync.native === 'function' ? fs.realpathSync.native : fs.realpathSync;

export const VIRTUAL_POLYFILLS_ID = '/@ngrs/polyfills.js';
export const VIRTUAL_ENTRY_ID = '/@ngrs/entry.js';
export const RESOLVED_POLYFILLS_ID = '\0ngrs:dev-polyfills.js';
export const RESOLVED_ENTRY_ID = '\0ngrs:dev-entry.js';

let cachedViteRuntime = null;
export async function loadViteDevRuntime() {
  if (cachedViteRuntime) return cachedViteRuntime;
  const viteMod = await import('vite');
  cachedViteRuntime = {
    createViteLogger: viteMod.createLogger,
    createServer: viteMod.createServer,
    isRolldownVite: 'rolldownVersion' in viteMod && Boolean(viteMod.rolldownVersion),
  };
  return cachedViteRuntime;
}

let cachedSelfSignedTls = null;

function derLen(len) {
  if (len < 0x80) return Buffer.from([len]);
  const bytes = [];
  let n = len;
  while (n > 0) {
    bytes.unshift(n & 0xff);
    n >>= 8;
  }
  return Buffer.from([0x80 | bytes.length, ...bytes]);
}

function derNode(tag, ...children) {
  const body = Buffer.concat(children);
  return Buffer.concat([Buffer.from([tag]), derLen(body.length), body]);
}

function derOid(oidNums) {
  const out = [40 * oidNums[0] + oidNums[1]];
  for (let i = 2; i < oidNums.length; i++) {
    let val = oidNums[i];
    const stack = [val & 0x7f];
    val >>>= 7;
    while (val > 0) {
      stack.unshift((val & 0x7f) | 0x80);
      val >>>= 7;
    }
    out.push(...stack);
  }
  return derNode(0x06, Buffer.from(out));
}

function derUtcTime(date) {
  const pad = (n) => String(n).padStart(2, '0');
  const yy = pad(date.getUTCFullYear() % 100);
  const str = `${yy}${pad(date.getUTCMonth() + 1)}${pad(date.getUTCDate())}${pad(date.getUTCHours())}${pad(date.getUTCMinutes())}${pad(date.getUTCSeconds())}Z`;
  return derNode(0x17, Buffer.from(str, 'ascii'));
}

/**
 * Generates an ephemeral X.509v3 self-signed development TLS keypair (`localhost` / `127.0.0.1`)
 * using pure Node `node:crypto` (zero external dependencies).
 */
export async function getOrCreateSelfSignedTls() {
  if (cachedSelfSignedTls) return cachedSelfSignedTls;
  const cryptoMod = await import('node:crypto');
  const { privateKey, publicKey } = cryptoMod.generateKeyPairSync('rsa', {
    modulusLength: 2048,
  });
  const spkiDer = publicKey.export({ type: 'spki', format: 'der' });
  const sigAlg = derNode(0x30, derOid([1, 2, 840, 113549, 1, 1, 11]), Buffer.from([0x05, 0x00]));
  const cnAttr = derNode(
    0x31,
    derNode(0x30, derOid([2, 5, 4, 3]), derNode(0x0c, Buffer.from('localhost', 'utf8'))),
  );
  const nameSeq = derNode(0x30, cnAttr);
  const now = new Date(Date.now() - 60_000);
  const until = new Date(Date.now() + 365 * 24 * 3600 * 1000);
  const validity = derNode(0x30, derUtcTime(now), derUtcTime(until));
  const version = derNode(0xa0, derNode(0x02, Buffer.from([0x02])));
  const serial = derNode(0x02, Buffer.from([0x01, ...cryptoMod.randomBytes(8)]));
  const sanValue = derNode(
    0x30,
    derNode(0x82, Buffer.from('localhost', 'ascii')),
    derNode(0x87, Buffer.from([127, 0, 0, 1])),
  );
  const extensions = derNode(
    0xa3,
    derNode(0x30, derNode(0x30, derOid([2, 5, 29, 17]), derNode(0x04, sanValue))),
  );
  const tbs = derNode(0x30, version, serial, sigAlg, nameSeq, validity, nameSeq, spkiDer, extensions);
  const signature = cryptoMod.sign('sha256', tbs, privateKey);
  const sigBitString = derNode(0x03, Buffer.from([0x00]), signature);
  const certDer = derNode(0x30, tbs, sigAlg, sigBitString);
  const b64Lines = certDer.toString('base64').match(/.{1,64}/g)?.join('\n') || '';
  const certPem = `-----BEGIN CERTIFICATE-----\n${b64Lines}\n-----END CERTIFICATE-----\n`;
  const keyPem = privateKey.export({ type: 'pkcs8', format: 'pem' });
  cachedSelfSignedTls = { key: keyPem, cert: certPem };
  return cachedSelfSignedTls;
}
