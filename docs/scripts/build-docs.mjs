#!/usr/bin/env node
/**
 * Compiles `docs/content/*.md` into `docs/src/app/data/docs.generated.ts`
 * and updates `docs/routes.txt` for `@ngrs/build:application` SSG prerendering.
 */
import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const DOCS_DIR = path.resolve(__dirname, '..');
const CONTENT_DIR = path.join(DOCS_DIR, 'content');
const OUT_TS = path.join(DOCS_DIR, 'src/app/data/docs.generated.ts');
const OUT_VER_TS = path.join(DOCS_DIR, 'src/app/data/version.generated.ts');
const OUT_ROUTES = path.join(DOCS_DIR, 'routes.txt');

function escapeHtml(str) {
  return str
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

function slugify(text) {
  return text
    .toLowerCase()
    .replace(/[`*_~()[\]{}.,:;!?/\\'"@#%^&+=<>|]/g, '')
    .trim()
    .replace(/\s+/g, '-');
}

function renderInline(text) {
  let out = escapeHtml(text);
  out = out.replace(/`([^`]+)`/g, '<code>$1</code>');
  out = out.replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a href="$2" target="_blank" rel="noopener">$1</a>');
  out = out.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  out = out.replace(/\*([^*]+)\*/g, '<em>$1</em>');
  return out;
}

function parseFrontmatter(raw) {
  const match = raw.match(/^---\r?\n([\s\S]*?)\r?\n---\r?\n([\s\S]*)$/);
  if (!match) return { meta: {}, body: raw };
  const meta = {};
  for (const line of match[1].split(/\r?\n/)) {
    const idx = line.indexOf(':');
    if (idx > 0) {
      const k = line.slice(0, idx).trim();
      const v = line.slice(idx + 1).trim();
      meta[k] = /^\d+$/.test(v) ? Number(v) : v;
    }
  }
  return { meta, body: match[2] };
}

function compileMarkdown(body) {
  const lines = body.split(/\r?\n/);
  const html = [];
  const toc = [];
  const plainChunks = [];

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];

    // Fenced code block
    const fence = line.match(/^```([a-zA-Z0-9_-]*)/);
    if (fence) {
      const lang = fence[1] || 'text';
      const codeLines = [];
      i++;
      while (i < lines.length && !lines[i].startsWith('```')) {
        codeLines.push(lines[i]);
        i++;
      }
      i++; // skip closing ```
      const codeText = codeLines.join('\n');
      plainChunks.push(codeText);
      html.push(
        `<div class="code-block" data-lang="${escapeHtml(lang)}">` +
          `<div class="code-head"><span class="code-lang">${escapeHtml(lang)}</span>` +
          `<button type="button" class="copy-btn" data-copy="1">Copy</button></div>` +
          `<pre><code class="language-${escapeHtml(lang)}">${escapeHtml(codeText)}</code></pre></div>`,
      );
      continue;
    }

    // Horizontal rule
    if (/^---+\s*$/.test(line.trim())) {
      html.push('<hr />');
      i++;
      continue;
    }

    // Headings
    const heading = line.match(/^(#{1,6})\s+(.+)$/);
    if (heading) {
      const level = heading[1].length;
      const text = heading[2].trim();
      const id = slugify(text);
      if (level === 2 || level === 3) {
        toc.push({ id, text: text.replace(/`/g, ''), level });
      }
      plainChunks.push(text.replace(/`/g, ''));
      html.push(`<h${level} id="${id}">${renderInline(text)}</h${level}>`);
      i++;
      continue;
    }

    // Callout / blockquote
    if (line.startsWith('>')) {
      const quoteLines = [];
      while (i < lines.length && lines[i].startsWith('>')) {
        quoteLines.push(lines[i].replace(/^>\s?/, ''));
        i++;
      }
      const joined = quoteLines.join(' ').replace(/^\[!(TIP|NOTE|IMPORTANT|WARNING)\]\s*/i, '');
      plainChunks.push(joined);
      html.push(`<blockquote class="callout"><p>${renderInline(joined)}</p></blockquote>`);
      continue;
    }

    // Markdown table
    if (line.trim().startsWith('|') && i + 1 < lines.length && /^\s*\|[:\s-|]+\|\s*$/.test(lines[i + 1])) {
      const parseRow = (row) =>
        row
          .trim()
          .replace(/^\|/, '')
          .replace(/\|$/, '')
          .split(/(?<!\\)\|/)
          .map((c) => c.replace(/\\\|/g, '|').trim());
      const headers = parseRow(line);
      i += 2; // skip header + separator
      const rows = [];
      while (i < lines.length && lines[i].trim().startsWith('|')) {
        rows.push(parseRow(lines[i]));
        i++;
      }
      plainChunks.push(headers.join(' '), ...rows.flat());
      html.push(
        `<div class="table-wrap"><table><thead><tr>${headers.map((h) => `<th>${renderInline(h)}</th>`).join('')}</tr></thead>` +
          `<tbody>${rows.map((r) => `<tr>${r.map((c) => `<td>${renderInline(c)}</td>`).join('')}</tr>`).join('')}</tbody></table></div>`,
      );
      continue;
    }

    // Unordered list
    if (/^[-*]\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^[-*]\s+/.test(lines[i])) {
        const item = lines[i].replace(/^[-*]\s+/, '');
        items.push(item);
        i++;
      }
      plainChunks.push(...items);
      html.push(`<ul>${items.map((it) => `<li>${renderInline(it)}</li>`).join('')}</ul>`);
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i])) {
        const item = lines[i].replace(/^\d+\.\s+/, '');
        items.push(item);
        i++;
      }
      plainChunks.push(...items);
      html.push(`<ol>${items.map((it) => `<li>${renderInline(it)}</li>`).join('')}</ol>`);
      continue;
    }

    if (!line.trim()) {
      i++;
      continue;
    }

    // Paragraph
    const para = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !/^---+\s*$/.test(lines[i].trim()) &&
      !lines[i].startsWith('#') &&
      !lines[i].startsWith('```') &&
      !lines[i].startsWith('>') &&
      !lines[i].trim().startsWith('|') &&
      !/^[-*]\s+/.test(lines[i]) &&
      !/^\d+\.\s+/.test(lines[i])
    ) {
      para.push(lines[i].trim());
      i++;
    }
    if (para.length === 0) {
      para.push(lines[i].trim());
      i++;
    }
    const text = para.join(' ');
    plainChunks.push(text.replace(/`/g, ''));
    html.push(`<p>${renderInline(text)}</p>`);
  }

  return {
    html: html.join('\n'),
    toc,
    plainText: plainChunks.join(' ').replace(/\s+/g, ' ').trim(),
  };
}

async function main() {
  const files = (await fs.readdir(CONTENT_DIR)).filter((f) => f.endsWith('.md')).sort();
  const docs = [];

  const docsWithRaw = [];

  for (const file of files) {
    const slug = file.replace(/\.md$/, '');
    const raw = await fs.readFile(path.join(CONTENT_DIR, file), 'utf8');
    const { meta, body } = parseFrontmatter(raw);
    const compiled = compileMarkdown(body);
    const entry = {
      slug,
      title: String(meta.title || slug),
      section: String(meta.section || 'Guide'),
      order: Number(meta.order || 99),
      description: String(meta.description || ''),
      toc: compiled.toc,
      html: compiled.html,
      plainText: compiled.plainText,
      rawMarkdown: body.trim(),
    };
    docs.push(entry);
    docsWithRaw.push({ ...entry, rawBody: body.trim() });
  }

  docs.sort((a, b) => a.order - b.order);
  docsWithRaw.sort((a, b) => a.order - b.order);

  const rootPkg = JSON.parse(await fs.readFile(path.resolve(DOCS_DIR, '..', 'package.json'), 'utf8'));
  const version = rootPkg.version || '0.3.31';

  await fs.mkdir(path.dirname(OUT_TS), { recursive: true });
  await fs.writeFile(
    OUT_VER_TS,
    `// Auto-generated by docs/scripts/build-docs.mjs — do not edit manually.\n` +
      `export const NGRS_VERSION = ${JSON.stringify(version)};\n`,
    'utf8',
  );
  await fs.writeFile(
    OUT_TS,
    `// Auto-generated by docs/scripts/build-docs.mjs — do not edit manually.\n` +
      `export interface DocTocItem {\n  id: string;\n  text: string;\n  level: number;\n}\n\n` +
      `export interface DocPage {\n  slug: string;\n  title: string;\n  section: string;\n  order: number;\n  description: string;\n  toc: DocTocItem[];\n  html: string;\n  plainText: string;\n  rawMarkdown: string;\n}\n\n` +
      `export const NGRS_VERSION = ${JSON.stringify(version)};\n\n` +
      `export const DOC_PAGES: DocPage[] = ${JSON.stringify(docs, null, 2)};\n`,
    'utf8',
  );

  const routes = ['/', '/docs', '/sandbox', ...docs.map((d) => `/docs/${d.slug}`)];
  await fs.writeFile(OUT_ROUTES, `${routes.join('\n')}\n`, 'utf8');

  // Generate SEO sitemap.xml, robots.txt, and AI-ready llms.txt + llms-full.txt in docs/public/
  const publicDir = path.join(DOCS_DIR, 'public');
  const siteOrigin = 'https://ngrs.dev';
  const today = new Date().toISOString().slice(0, 10);

  const canonicalPaths = ['/', '/sandbox', ...docs.map((d) => `/docs/${d.slug}`)];
  const sitemapXml =
    `<?xml version="1.0" encoding="UTF-8"?>\n` +
    `<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n` +
    canonicalPaths
      .map(
        (p) =>
          `  <url><loc>${siteOrigin}${p}</loc><lastmod>${today}</lastmod><priority>${
            p === '/' ? '1.0' : p === '/sandbox' ? '0.9' : '0.8'
          }</priority></url>`,
      )
      .join('\n') +
    `\n</urlset>\n`;
  await fs.writeFile(path.join(publicDir, 'sitemap.xml'), sitemapXml, 'utf8');

  const robotsTxt = `User-agent: *\nAllow: /\n\nSitemap: ${siteOrigin}/sitemap.xml\n`;
  await fs.writeFile(path.join(publicDir, 'robots.txt'), robotsTxt, 'utf8');

  const llmsIndex = [
    `# ngrs (v${version})`,
    ``,
    `> End-to-end 100% Rust Angular Ivy compiler, Babel-free Partial-Ivy linker, Language Server (ngrs lsp), linter, formatter, Vite 8 (Rolldown) & Bun bundler, Nx monorepo plugin, Native Federation, and browser WASM IDE.`,
    ``,
    `- Quick install: \`npm i -D @ngrs/build @ngrs/compiler && npx ngrs init\``,
    `- Scaffold new project: \`npm create ngrs@latest my-app\``,
    `- Interactive browser WASM IDE: ${siteOrigin}/sandbox`,
    `- Full concatenated LLM reference: ${siteOrigin}/llms-full.txt`,
    ``,
    `## Documentation`,
    ...docs.map((d) => `- [${d.title}](${siteOrigin}/docs/${d.slug}): ${d.description}`),
    ``,
  ].join('\n');
  await fs.writeFile(path.join(publicDir, 'llms.txt'), llmsIndex, 'utf8');

  const llmsFull = [
    `# ngrs v${version} — Complete Technical Reference`,
    ``,
    `Repository: https://github.com/truonglv95/ngrs`,
    `Website: ${siteOrigin}`,
    ``,
    ...docsWithRaw.map(
      (d) => `---\nSource: ${siteOrigin}/docs/${d.slug}\nSection: ${d.section}\n\n${d.rawBody}\n`,
    ),
  ].join('\n');
  await fs.writeFile(path.join(publicDir, 'llms-full.txt'), llmsFull, 'utf8');

  console.log(
    `[docs] Compiled ${docs.length} markdown pages -> src/app/data/docs.generated.ts (${routes.length} routes, sitemap.xml, llms.txt)`,
  );
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
