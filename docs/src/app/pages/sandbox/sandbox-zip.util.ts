/**
 * Zero-dependency browser PKZIP builder (uncompressed STORE method + CRC-32, UTF-8 filenames).
 * Exports any `/sandbox` virtual workspace into a standard Angular CLI `.zip` archive.
 */

const CRC32_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[i] = c >>> 0;
  }
  return table;
})();

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i++) {
    crc = CRC32_TABLE[(crc ^ bytes[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

export function buildWorkspaceZipBlob(
  files: Record<string, string>,
  rootFolder = 'ngrs-sandbox',
): Blob {
  const encoder = new TextEncoder();
  const entries = Object.entries(files)
    .filter(([p]) => !p.startsWith('/node_modules/') && !p.startsWith('/.ngrs/') && !p.startsWith('/dist/'))
    .sort(([a], [b]) => a.localeCompare(b));

  const localChunks: Uint8Array[] = [];
  const centralChunks: Uint8Array[] = [];
  let offset = 0;

  const now = new Date();
  const dosTime =
    ((now.getHours() & 0x1f) << 11) |
    ((now.getMinutes() & 0x3f) << 5) |
    ((now.getSeconds() >> 1) & 0x1f);
  const dosDate =
    (((Math.max(1980, now.getFullYear()) - 1980) & 0x7f) << 9) |
    (((now.getMonth() + 1) & 0x0f) << 5) |
    (now.getDate() & 0x1f);

  for (const [rawPath, content] of entries) {
    const cleanRel = rawPath.replace(/^\/+/, '');
    if (!cleanRel) continue;
    const zipPath = rootFolder ? `${rootFolder}/${cleanRel}` : cleanRel;
    const nameBytes = encoder.encode(zipPath);
    const dataBytes = encoder.encode(content);
    const checksum = crc32(dataBytes);

    // Local File Header (30 bytes + filename)
    const localHeader = new Uint8Array(30 + nameBytes.length);
    const lv = new DataView(localHeader.buffer);
    lv.setUint32(0, 0x04034b50, true); // signature
    lv.setUint16(4, 20, true); // version needed (2.0)
    lv.setUint16(6, 0x0800, true); // general purpose bit flag (UTF-8)
    lv.setUint16(8, 0, true); // compression method: 0 = STORE
    lv.setUint16(10, dosTime, true);
    lv.setUint16(12, dosDate, true);
    lv.setUint32(14, checksum, true);
    lv.setUint32(18, dataBytes.length, true);
    lv.setUint32(22, dataBytes.length, true);
    lv.setUint16(26, nameBytes.length, true);
    lv.setUint16(28, 0, true); // extra field length
    localHeader.set(nameBytes, 30);

    // Central Directory Header (46 bytes + filename)
    const centralHeader = new Uint8Array(46 + nameBytes.length);
    const cv = new DataView(centralHeader.buffer);
    cv.setUint32(0, 0x02014b50, true); // signature
    cv.setUint16(4, 20, true); // version made by
    cv.setUint16(6, 20, true); // version needed
    cv.setUint16(8, 0x0800, true); // UTF-8 flag
    cv.setUint16(10, 0, true); // STORE
    cv.setUint16(12, dosTime, true);
    cv.setUint16(14, dosDate, true);
    cv.setUint32(16, checksum, true);
    cv.setUint32(20, dataBytes.length, true);
    cv.setUint32(24, dataBytes.length, true);
    cv.setUint16(28, nameBytes.length, true);
    cv.setUint16(30, 0, true); // extra len
    cv.setUint16(32, 0, true); // comment len
    cv.setUint16(34, 0, true); // disk number
    cv.setUint16(36, 0, true); // internal attrs
    cv.setUint32(38, 0, true); // external attrs
    cv.setUint32(42, offset, true); // relative offset of local header
    centralHeader.set(nameBytes, 46);

    localChunks.push(localHeader, dataBytes);
    centralChunks.push(centralHeader);
    offset += localHeader.length + dataBytes.length;
  }

  let centralSize = 0;
  for (const c of centralChunks) centralSize += c.length;

  // End of Central Directory Record (22 bytes)
  const eocd = new Uint8Array(22);
  const ev = new DataView(eocd.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(4, 0, true);
  ev.setUint16(6, 0, true);
  ev.setUint16(8, centralChunks.length, true);
  ev.setUint16(10, centralChunks.length, true);
  ev.setUint32(12, centralSize, true);
  ev.setUint32(16, offset, true);
  ev.setUint16(20, 0, true);

  return new Blob([...localChunks, ...centralChunks, eocd] as BlobPart[], {
    type: 'application/zip',
  });
}

export function downloadWorkspaceZip(
  files: Record<string, string>,
  archiveName = 'ngrs-sandbox.zip',
): void {
  const rootFolder = archiveName.replace(/\.zip$/i, '') || 'ngrs-sandbox';
  const blob = buildWorkspaceZipBlob(files, rootFolder);
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = archiveName;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1500);
}

const TEXT_FILE_RE =
  /\.(?:ts|mts|cts|js|mjs|cjs|html|htm|scss|sass|css|json|md|txt|svg|yml|yaml|toml)$/i;

async function inflateRawBytes(compressed: Uint8Array): Promise<Uint8Array> {
  if (typeof DecompressionStream === 'undefined') {
    throw new Error('DecompressionStream is not supported in this browser.');
  }
  const ds = new DecompressionStream('deflate-raw');
  const writer = ds.writable.getWriter();
  writer.write(compressed as unknown as BufferSource);
  writer.close();
  const reader = ds.readable.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    if (value) {
      chunks.push(value);
      total += value.byteLength;
    }
  }
  const out = new Uint8Array(total);
  let pos = 0;
  for (const c of chunks) {
    out.set(c, pos);
    pos += c.byteLength;
  }
  return out;
}

/**
 * Extracts text source files from a `.zip` ArrayBuffer (supports STORE `0` and DEFLATE `8`),
 * stripping any single top-level wrapper directory (e.g. GitHub repo archives or exported ZIPs).
 */
export async function extractWorkspaceZip(
  buffer: ArrayBuffer,
): Promise<Record<string, string>> {
  const bytes = new Uint8Array(buffer);
  const view = new DataView(buffer);
  const decoder = new TextDecoder('utf-8');

  // Locate End of Central Directory (0x06054b50) scanning backwards
  let eocdOffset = -1;
  const minEocd = Math.max(0, bytes.length - 65557);
  for (let i = bytes.length - 22; i >= minEocd; i--) {
    if (view.getUint32(i, true) === 0x06054b50) {
      eocdOffset = i;
      break;
    }
  }
  if (eocdOffset < 0) {
    throw new Error('Invalid .zip archive (missing End of Central Directory).');
  }

  const totalEntries = view.getUint16(eocdOffset + 10, true);
  let cdOffset = view.getUint32(eocdOffset + 16, true);
  const rawEntries: Array<{ relPath: string; content: string }> = [];

  for (let idx = 0; idx < totalEntries && cdOffset + 46 <= bytes.length; idx++) {
    if (view.getUint32(cdOffset, true) !== 0x02014b50) break;
    const method = view.getUint16(cdOffset + 10, true);
    const compSize = view.getUint32(cdOffset + 20, true);
    const uncompSize = view.getUint32(cdOffset + 24, true);
    const nameLen = view.getUint16(cdOffset + 28, true);
    const extraLen = view.getUint16(cdOffset + 30, true);
    const commentLen = view.getUint16(cdOffset + 32, true);
    const localHeaderOffset = view.getUint32(cdOffset + 42, true);
    const rawName = decoder.decode(bytes.subarray(cdOffset + 46, cdOffset + 46 + nameLen));
    cdOffset += 46 + nameLen + extraLen + commentLen;

    const norm = rawName.replace(/\\/g, '/').replace(/^\/+/, '');
    if (
      !norm ||
      norm.endsWith('/') ||
      uncompSize > 512 * 1024 ||
      norm.includes('/node_modules/') ||
      norm.startsWith('node_modules/') ||
      norm.includes('/.git/') ||
      norm.startsWith('.git/') ||
      norm.includes('/.angular/') ||
      norm.includes('/dist/') ||
      norm.endsWith('.DS_Store')
    ) {
      continue;
    }
    const baseName = norm.split('/').pop() || '';
    if (!TEXT_FILE_RE.test(baseName) && baseName !== '.gitignore') continue;

    if (localHeaderOffset + 30 > bytes.length || view.getUint32(localHeaderOffset, true) !== 0x04034b50) {
      continue;
    }
    const localNameLen = view.getUint16(localHeaderOffset + 26, true);
    const localExtraLen = view.getUint16(localHeaderOffset + 28, true);
    const dataStart = localHeaderOffset + 30 + localNameLen + localExtraLen;
    const slice = bytes.subarray(dataStart, dataStart + compSize);

    let fileBytes: Uint8Array;
    if (method === 0) {
      fileBytes = slice;
    } else if (method === 8) {
      fileBytes = await inflateRawBytes(slice);
    } else {
      continue;
    }
    rawEntries.push({ relPath: norm, content: decoder.decode(fileBytes) });
  }

  if (rawEntries.length === 0) {
    throw new Error('No Angular/TypeScript source files found in .zip archive.');
  }

  // Strip common single top-level directory if present (e.g. `my-app/package.json` -> `/package.json`)
  const firstSegs = new Set(
    rawEntries.map((e) => (e.relPath.includes('/') ? e.relPath.split('/')[0] : '')),
  );
  const stripPrefix =
    firstSegs.size === 1 && !firstSegs.has('') ? `${[...firstSegs][0]}/` : '';

  const out: Record<string, string> = {};
  for (const entry of rawEntries) {
    const stripped = stripPrefix && entry.relPath.startsWith(stripPrefix)
      ? entry.relPath.slice(stripPrefix.length)
      : entry.relPath;
    if (stripped) {
      out['/' + stripped.replace(/^\/+/, '')] = entry.content;
    }
  }
  return out;
}
