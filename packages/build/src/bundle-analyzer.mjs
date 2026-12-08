import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';

function toPosix(p) {
  return String(p || '').replace(/\\/g, '/');
}

function classifyModuleId(rawId, workspaceRoot) {
  const clean = toPosix(String(rawId || '').replace(/^\0+/, '').split('?')[0]);
  if (!clean) {
    return { label: '(runtime)', packageName: '(runtime)', isVendor: false };
  }
  const nmIdx = clean.lastIndexOf('/node_modules/');
  if (nmIdx !== -1) {
    const after = clean.slice(nmIdx + '/node_modules/'.length);
    const parts = after.split('/');
    const pkgName =
      parts[0]?.startsWith('@') && parts.length >= 2 ? `${parts[0]}/${parts[1]}` : parts[0];
    return {
      label: `node_modules/${after}`,
      packageName: pkgName || 'vendor',
      isVendor: true,
    };
  }
  const wsPosix = `${toPosix(path.resolve(workspaceRoot || '.')).replace(/\/+$/, '')}/`;
  const rel = clean.startsWith(wsPosix) ? clean.slice(wsPosix.length) : clean;
  return {
    label: rel,
    packageName: '(app)',
    isVendor: false,
  };
}

function computeCompressedSizes(contents) {
  const buf = Buffer.isBuffer(contents) ? contents : Buffer.from(String(contents ?? ''), 'utf8');
  const raw = buf.byteLength;
  if (raw === 0) {
    return { raw: 0, gzip: 0, brotli: 0 };
  }
  const gzip = zlib.gzipSync(buf, { level: 6 }).byteLength;
  const brotli = zlib.brotliCompressSync(buf, {
    params: {
      [zlib.constants.BROTLI_PARAM_QUALITY]: 4,
    },
  }).byteLength;
  return { raw, gzip, brotli };
}

/**
 * Builds normalized bundle + module treemap analysis data from emitted build outputs.
 *
 * @param {{
 *   projectName?: string,
 *   workspaceRoot?: string,
 *   statsFiles: Array<{ path: string, contents?: string | Buffer, size: number, initial?: boolean, name?: string }>,
 *   emittedOutputs?: Array<any>,
 * }} input
 */
export function buildBundleAnalysisModel(input) {
  const workspaceRoot = input.workspaceRoot || process.cwd();
  const chunkByFile = new Map();
  for (const item of input.emittedOutputs || []) {
    if (item && item.type === 'chunk' && item.fileName) {
      chunkByFile.set(toPosix(item.fileName), item);
    }
  }

  const bundles = [];
  const packageTotals = new Map();
  let totalRaw = 0;
  let totalGzip = 0;
  let totalBrotli = 0;
  let initialRaw = 0;
  let initialGzip = 0;
  let initialBrotli = 0;

  for (const sf of input.statsFiles || []) {
    const fileName = toPosix(sf.path);
    const sizes =
      sf.contents !== undefined
        ? computeCompressedSizes(sf.contents)
        : { raw: sf.size || 0, gzip: Math.round((sf.size || 0) * 0.35), brotli: Math.round((sf.size || 0) * 0.3) };

    const isStyle = fileName.endsWith('.css');
    const initial = Boolean(sf.initial);
    totalRaw += sizes.raw;
    totalGzip += sizes.gzip;
    totalBrotli += sizes.brotli;
    if (initial) {
      initialRaw += sizes.raw;
      initialGzip += sizes.gzip;
      initialBrotli += sizes.brotli;
    }

    const rawModules = [];
    const bundlerChunk = chunkByFile.get(fileName);
    if (bundlerChunk?.modules && typeof bundlerChunk.modules === 'object') {
      for (const [modId, modMeta] of Object.entries(bundlerChunk.modules)) {
        const weight = Math.max(
          1,
          Number(modMeta?.renderedLength ?? modMeta?.originalLength ?? 0) || 1,
        );
        rawModules.push({ modId, weight });
      }
    } else if (Array.isArray(bundlerChunk?.moduleIds) && bundlerChunk.moduleIds.length > 0) {
      for (const modId of bundlerChunk.moduleIds) {
        let weight = 100;
        try {
          if (fs.existsSync(modId)) {
            weight = Math.max(1, fs.statSync(modId).size);
          }
        } catch {
          // Keep default weight
        }
        rawModules.push({ modId, weight });
      }
    }

    const modules = [];
    if (rawModules.length > 0 && sizes.raw > 0) {
      const weightSum = rawModules.reduce((acc, m) => acc + m.weight, 0) || 1;
      for (const m of rawModules) {
        const ratio = m.weight / weightSum;
        const info = classifyModuleId(m.modId, workspaceRoot);
        const modRaw = Math.max(1, Math.round(sizes.raw * ratio));
        const modGzip = Math.max(1, Math.round(sizes.gzip * ratio));
        const modBrotli = Math.max(1, Math.round(sizes.brotli * ratio));
        modules.push({
          id: info.label,
          pkg: info.packageName,
          vendor: info.isVendor,
          raw: modRaw,
          gzip: modGzip,
          brotli: modBrotli,
        });
        const prev = packageTotals.get(info.packageName) || {
          name: info.packageName,
          vendor: info.isVendor,
          raw: 0,
          gzip: 0,
          brotli: 0,
          moduleCount: 0,
        };
        prev.raw += modRaw;
        prev.gzip += modGzip;
        prev.brotli += modBrotli;
        prev.moduleCount += 1;
        packageTotals.set(info.packageName, prev);
      }
      modules.sort((a, b) => b.raw - a.raw);
    } else {
      const pkgKey = isStyle ? '(styles)' : '(bundle)';
      modules.push({
        id: fileName,
        pkg: pkgKey,
        vendor: false,
        raw: sizes.raw,
        gzip: sizes.gzip,
        brotli: sizes.brotli,
      });
      const prev = packageTotals.get(pkgKey) || {
        name: pkgKey,
        vendor: false,
        raw: 0,
        gzip: 0,
        brotli: 0,
        moduleCount: 0,
      };
      prev.raw += sizes.raw;
      prev.gzip += sizes.gzip;
      prev.brotli += sizes.brotli;
      prev.moduleCount += 1;
      packageTotals.set(pkgKey, prev);
    }

    bundles.push({
      file: fileName,
      name: sf.name || path.basename(fileName),
      kind: isStyle ? 'style' : initial ? 'initial' : 'lazy',
      initial,
      raw: sizes.raw,
      gzip: sizes.gzip,
      brotli: sizes.brotli,
      modules,
    });
  }

  bundles.sort((a, b) => b.raw - a.raw);
  const packages = [...packageTotals.values()].sort((a, b) => b.raw - a.raw);

  return {
    projectName: input.projectName || 'angular-app',
    generatedAt: new Date().toISOString(),
    totals: {
      raw: totalRaw,
      gzip: totalGzip,
      brotli: totalBrotli,
      initialRaw,
      initialGzip,
      initialBrotli,
      bundleCount: bundles.length,
    },
    bundles,
    packages,
  };
}

/**
 * Generates a 100% self-contained, zero-CDN interactive Squarified Treemap HTML report.
 *
 * @param {ReturnType<typeof buildBundleAnalysisModel>} model
 * @returns {string}
 */
export function renderBundleAnalyzerHtml(model) {
  const safeJson = JSON.stringify(model).replace(/<\//g, '<\\/');
  const title = `ngrs Bundle Analyzer — ${String(model.projectName || 'app').replace(/[<>&"]/g, '')}`;

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>${title}</title>
<style>
  :root {
    --bg: #0b1020;
    --panel: #131a2e;
    --border: #25304d;
    --text: #e6edf7;
    --muted: #93a3c0;
    --accent: #4f8cff;
  }
  * { box-sizing: border-box; }
  body {
    margin: 0;
    font-family: ui-sans-serif, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
    background: var(--bg);
    color: var(--text);
    height: 100vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
    background: var(--panel);
    border-bottom: 1px solid var(--border);
  }
  .brand { font-weight: 700; font-size: 15px; letter-spacing: 0.2px; }
  .badge {
    font-size: 12px;
    padding: 3px 8px;
    border-radius: 999px;
    background: #1c2744;
    color: #b7cbff;
    border: 1px solid #2f4272;
  }
  .controls { display: flex; align-items: center; gap: 8px; margin-left: auto; flex-wrap: wrap; }
  .seg { display: inline-flex; background: #0d1326; border: 1px solid var(--border); border-radius: 6px; overflow: hidden; }
  .seg button {
    background: transparent;
    color: var(--muted);
    border: 0;
    padding: 5px 10px;
    font-size: 12px;
    cursor: pointer;
  }
  .seg button.active { background: var(--accent); color: #fff; font-weight: 600; }
  input[type="search"] {
    background: #0d1326;
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 5px 10px;
    font-size: 12px;
    width: 210px;
  }
  main { flex: 1; display: grid; grid-template-columns: 290px 1fr; min-height: 0; }
  aside {
    background: var(--panel);
    border-right: 1px solid var(--border);
    overflow-y: auto;
    padding: 12px;
    font-size: 12px;
  }
  aside h3 { margin: 8px 0; font-size: 11px; text-transform: uppercase; letter-spacing: 0.8px; color: var(--muted); }
  .pkg-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 6px 8px;
    border-radius: 5px;
    cursor: pointer;
    margin-bottom: 3px;
  }
  .pkg-row:hover, .pkg-row.selected { background: #1d2846; }
  .pkg-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 175px; }
  .pkg-size { color: #b7cbff; font-variant-numeric: tabular-nums; }
  #stage { position: relative; width: 100%; height: 100%; overflow: hidden; }
  canvas { display: block; width: 100%; height: 100%; cursor: pointer; }
  #tooltip {
    position: fixed;
    pointer-events: none;
    background: rgba(11, 16, 32, 0.96);
    border: 1px solid #3c5288;
    border-radius: 8px;
    padding: 8px 10px;
    font-size: 12px;
    line-height: 1.45;
    box-shadow: 0 8px 24px rgba(0,0,0,0.45);
    display: none;
    z-index: 50;
    max-width: 420px;
    word-break: break-all;
  }
</style>
</head>
<body>
<header>
  <span class="brand">ngrs Bundle Treemap</span>
  <span class="badge" id="projectBadge"></span>
  <span class="badge" id="summaryBadge"></span>
  <button id="zoomOutBtn" style="display:none;background:#24335a;color:#fff;border:1px solid #3b528d;border-radius:6px;padding:4px 10px;font-size:12px;cursor:pointer;">← All Bundles</button>
  <div class="controls">
    <div class="seg" id="kindGroup">
      <button data-kind="all" class="active">All</button>
      <button data-kind="initial">Initial</button>
      <button data-kind="lazy">Lazy</button>
      <button data-kind="style">Styles</button>
    </div>
    <div class="seg" id="metricGroup">
      <button data-metric="raw">Raw</button>
      <button data-metric="gzip" class="active">Gzip</button>
      <button data-metric="brotli">Brotli</button>
    </div>
    <input id="searchBox" type="search" placeholder="Filter modules or packages..." />
  </div>
</header>
<main>
  <aside>
    <h3>Bundles</h3>
    <div id="bundleList"></div>
    <h3>Top Packages</h3>
    <div id="pkgList"></div>
  </aside>
  <div id="stage">
    <canvas id="treemapCanvas"></canvas>
  </div>
</main>
<div id="tooltip"></div>
<script id="ngrs-bundle-data" type="application/json">${safeJson}</script>
<script>
(() => {
  const DATA = JSON.parse(document.getElementById('ngrs-bundle-data').textContent);
  let metric = 'gzip';
  let kindFilter = 'all';
  let query = '';
  let focusedBundle = null;
  let hitBoxes = [];

  const PALETTE = ['#2b59c3', '#1f7a8c', '#7b4b94', '#2d8a5b', '#b5651d', '#9b3d5a', '#3b6998', '#4f6d7a'];
  const fmt = (b) => b >= 1048576 ? (b / 1048576).toFixed(2) + ' MiB' : b >= 1024 ? (b / 1024).toFixed(2) + ' KiB' : b + ' B';

  const canvas = document.getElementById('treemapCanvas');
  const ctx = canvas.getContext('2d');
  const tooltip = document.getElementById('tooltip');
  const zoomBtn = document.getElementById('zoomOutBtn');
  document.getElementById('projectBadge').textContent = DATA.projectName + ' (' + DATA.bundles.length + ' chunks)';

  function layoutTreemap(items, x, y, w, h) {
    const out = [];
    const total = items.reduce((s, it) => s + it.weight, 0);
    if (total <= 0 || w <= 2 || h <= 2 || items.length === 0) return out;
    function slice(list, rx, ry, rw, rh, sum) {
      if (!list.length || rw <= 1 || rh <= 1) return;
      if (list.length === 1) {
        out.push({ item: list[0], x: rx, y: ry, w: rw, h: rh });
        return;
      }
      let acc = 0, split = 0;
      for (let i = 0; i < list.length; i++) {
        acc += list[i].weight;
        if (acc >= sum / 2 || i === list.length - 2) { split = i + 1; break; }
      }
      const ratio = sum > 0 ? acc / sum : 0.5;
      if (rw >= rh) {
        const lw = rw * ratio;
        slice(list.slice(0, split), rx, ry, lw, rh, acc);
        slice(list.slice(split), rx + lw, ry, rw - lw, rh, sum - acc);
      } else {
        const lh = rh * ratio;
        slice(list.slice(0, split), rx, ry, rw, lh, acc);
        slice(list.slice(split), rx, ry + lh, rw, rh - lh, sum - acc);
      }
    }
    slice(items, x, y, w, h, total);
    return out;
  }

  function filteredBundles() {
    const q = query.trim().toLowerCase();
    return DATA.bundles
      .filter((b) => focusedBundle ? b.file === focusedBundle : (kindFilter === 'all' || b.kind === kindFilter))
      .map((b) => {
        const mods = q
          ? b.modules.filter((m) => m.id.toLowerCase().includes(q) || m.pkg.toLowerCase().includes(q))
          : b.modules;
        const sum = mods.reduce((s, m) => s + (m[metric] || 0), 0);
        return { ...b, filteredModules: mods, weight: Math.max(0, q ? sum : (b[metric] || 0)) };
      })
      .filter((b) => b.weight > 0);
  }

  function renderSidebar(bundles) {
    const bList = document.getElementById('bundleList');
    bList.innerHTML = '';
    for (const b of bundles) {
      const row = document.createElement('div');
      row.className = 'pkg-row' + (focusedBundle === b.file ? ' selected' : '');
      row.innerHTML = '<span class="pkg-name" title="' + b.file + '">' + b.file + '</span><span class="pkg-size">' + fmt(b.weight) + '</span>';
      row.onclick = () => { focusedBundle = focusedBundle === b.file ? null : b.file; refresh(); };
      bList.appendChild(row);
    }
    const pList = document.getElementById('pkgList');
    pList.innerHTML = '';
    for (const p of DATA.packages.slice(0, 18)) {
      const row = document.createElement('div');
      row.className = 'pkg-row';
      row.innerHTML = '<span class="pkg-name" title="' + p.name + '">' + p.name + '</span><span class="pkg-size">' + fmt(p[metric] || 0) + '</span>';
      row.onclick = () => {
        const sb = document.getElementById('searchBox');
        sb.value = sb.value === p.name ? '' : p.name;
        query = sb.value;
        refresh();
      };
      pList.appendChild(row);
    }
  }

  function refresh() {
    zoomBtn.style.display = focusedBundle ? 'inline-block' : 'none';
    const bundles = filteredBundles();
    const visibleSum = bundles.reduce((s, b) => s + b.weight, 0);
    document.getElementById('summaryBadge').textContent =
      metric.toUpperCase() + ': ' + fmt(visibleSum) + ' (Initial: ' + fmt(DATA.totals['initial' + metric[0].toUpperCase() + metric.slice(1)] || 0) + ')';
    renderSidebar(bundles);

    const rect = canvas.parentElement.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.max(1, Math.floor(rect.width * dpr));
    canvas.height = Math.max(1, Math.floor(rect.height * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, rect.width, rect.height);
    hitBoxes = [];

    const outer = layoutTreemap(bundles, 6, 6, rect.width - 12, rect.height - 12);
    outer.forEach((box, idx) => {
      const b = box.item;
      const color = PALETTE[idx % PALETTE.length];
      ctx.fillStyle = '#0f162b';
      ctx.fillRect(box.x, box.y, box.w, box.h);
      ctx.strokeStyle = '#314473';
      ctx.lineWidth = 1.5;
      ctx.strokeRect(box.x + 1, box.y + 1, Math.max(0, box.w - 2), Math.max(0, box.h - 2));

      const headerH = box.h > 32 ? 20 : 0;
      if (headerH > 0 && box.w > 55) {
        ctx.fillStyle = color;
        ctx.fillRect(box.x + 2, box.y + 2, box.w - 4, headerH);
        ctx.fillStyle = '#fff';
        ctx.font = '600 11px ui-sans-serif, system-ui, sans-serif';
        ctx.save();
        ctx.beginPath();
        ctx.rect(box.x + 4, box.y + 2, box.w - 8, headerH);
        ctx.clip();
        ctx.fillText(b.file + ' (' + fmt(b.weight) + ')', box.x + 6, box.y + 15);
        ctx.restore();
      }

      const modItems = b.filteredModules
        .map((m) => ({ ...m, weight: Math.max(1, m[metric] || 0) }))
        .sort((a, c) => c.weight - a.weight);
      const inner = layoutTreemap(
        modItems,
        box.x + 3,
        box.y + 3 + headerH,
        Math.max(0, box.w - 6),
        Math.max(0, box.h - 6 - headerH),
      );
      for (const mBox of inner) {
        ctx.fillStyle = mBox.item.vendor ? color + 'cc' : '#2a7f62dd';
        ctx.fillRect(mBox.x + 0.5, mBox.y + 0.5, Math.max(0, mBox.w - 1), Math.max(0, mBox.h - 1));
        if (mBox.w > 52 && mBox.h > 22) {
          ctx.fillStyle = '#f1f5ff';
          ctx.font = '11px ui-sans-serif, system-ui, sans-serif';
          ctx.save();
          ctx.beginPath();
          ctx.rect(mBox.x + 3, mBox.y + 2, mBox.w - 6, mBox.h - 4);
          ctx.clip();
          const shortLabel = mBox.item.id.split('/').slice(-2).join('/');
          ctx.fillText(shortLabel, mBox.x + 5, mBox.y + 14);
          if (mBox.h > 34) {
            ctx.fillStyle = '#cbd8f5';
            ctx.font = '10px ui-sans-serif, system-ui, sans-serif';
            ctx.fillText(fmt(mBox.item.weight), mBox.x + 5, mBox.y + 27);
          }
          ctx.restore();
        }
        hitBoxes.push({
          x: mBox.x,
          y: mBox.y,
          w: mBox.w,
          h: mBox.h,
          bundle: b,
          mod: mBox.item,
          visibleSum,
        });
      }
    });
  }

  zoomBtn.onclick = () => { focusedBundle = null; refresh(); };
  document.querySelectorAll('#metricGroup button').forEach((btn) => {
    btn.onclick = () => {
      document.querySelectorAll('#metricGroup button').forEach((el) => el.classList.remove('active'));
      btn.classList.add('active');
      metric = btn.dataset.metric;
      refresh();
    };
  });
  document.querySelectorAll('#kindGroup button').forEach((btn) => {
    btn.onclick = () => {
      document.querySelectorAll('#kindGroup button').forEach((el) => el.classList.remove('active'));
      btn.classList.add('active');
      kindFilter = btn.dataset.kind;
      focusedBundle = null;
      refresh();
    };
  });
  document.getElementById('searchBox').oninput = (e) => { query = e.target.value; refresh(); };
  window.addEventListener('resize', refresh);

  canvas.addEventListener('mousemove', (e) => {
    const r = canvas.getBoundingClientRect();
    const mx = e.clientX - r.left, my = e.clientY - r.top;
    const hit = hitBoxes.find((b) => mx >= b.x && mx <= b.x + b.w && my >= b.y && my <= b.y + b.h);
    if (!hit) { tooltip.style.display = 'none'; return; }
    const pct = hit.visibleSum > 0 ? ((hit.mod[metric] / hit.visibleSum) * 100).toFixed(1) : '0.0';
    tooltip.innerHTML =
      '<strong>' + hit.mod.id + '</strong><br/>' +
      'Chunk: <code>' + hit.bundle.file + '</code> (' + hit.bundle.kind + ')<br/>' +
      'Package: <code>' + hit.mod.pkg + '</code><br/>' +
      'Raw: <b>' + fmt(hit.mod.raw) + '</b> · Gzip: <b>' + fmt(hit.mod.gzip) + '</b> · Brotli: <b>' + fmt(hit.mod.brotli) + '</b> (' + pct + '%)';
    tooltip.style.display = 'block';
    tooltip.style.left = Math.min(window.innerWidth - 340, e.clientX + 14) + 'px';
    tooltip.style.top = Math.min(window.innerHeight - 110, e.clientY + 14) + 'px';
  });
  canvas.addEventListener('mouseleave', () => { tooltip.style.display = 'none'; });
  canvas.addEventListener('click', (e) => {
    const r = canvas.getBoundingClientRect();
    const mx = e.clientX - r.left, my = e.clientY - r.top;
    const hit = hitBoxes.find((b) => mx >= b.x && mx <= b.x + b.w && my >= b.y && my <= b.y + b.h);
    if (hit) {
      focusedBundle = focusedBundle === hit.bundle.file ? null : hit.bundle.file;
      refresh();
    }
  });

  refresh();
})();
</script>
</body>
</html>
`;
}

/**
 * Generates and writes the interactive bundle analyzer HTML report (`stats.html`).
 */
export async function writeBundleAnalyzerReport(options) {
  const model = buildBundleAnalysisModel(options);
  const html = renderBundleAnalyzerHtml(model);
  const outPath =
    typeof options.reportPath === 'string' && options.reportPath.trim()
      ? path.resolve(options.workspaceRoot || process.cwd(), options.reportPath.trim())
      : path.join(options.outputBaseDir, 'stats.html');
  await fs.promises.mkdir(path.dirname(outPath), { recursive: true });
  await fs.promises.writeFile(outPath, html, 'utf8');
  return { reportPath: outPath, model };
}
