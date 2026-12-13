'use strict';
// Google Drive's "can't scan this file for viruses" page (big files): it holds a form (id, export, confirm, uuid...).
// Sending that form (a plain GET) gives the real file.
const { request } = require('./http');

function isDriveHost(url) {
  let h = '';
  try { h = new URL(url).hostname.toLowerCase(); } catch { return false; }
  return h === 'drive.google.com' || h === 'docs.google.com' || h.endsWith('.usercontent.google.com');
}

const unescapeHtml = (s) => String(s).replace(/&amp;/g, '&').replace(/&#39;/g, "'").replace(/&quot;/g, '"').replace(/&lt;/g, '<').replace(/&gt;/g, '>');
const attr = (tag, name) => { const m = new RegExp(`(?:^|[\\s<])${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, 'i').exec(tag); return m ? unescapeHtml(m[1] ?? m[2] ?? m[3]) : null; };

function confirmUrl(html, base) {
  const forms = String(html).match(/<form[\s\S]*?<\/form>/gi) || [];
  for (const form of forms) {
    const action = attr(form.slice(0, form.indexOf('>') + 1), 'action');
    const pairs = [];
    for (const tag of form.match(/<input[^>]*>/gi) || []) {
      const n = attr(tag, 'name');
      if (n) { pairs.push([n, attr(tag, 'value') || '']); }
    }
    if (action && pairs.some(([k]) => k === 'id') && pairs.some(([k]) => k === 'confirm' || k === 'uuid')) {
      const u = new URL(action, base);
      u.search = '';
      for (const [k, v] of pairs) { u.searchParams.append(k, v); }
      return u.toString();
    }
  }
  for (const m of String(html).matchAll(/href\s*=\s*"([^"]+)"/gi)) {
    const h = unescapeHtml(m[1]);
    if (h.includes('export=download') && h.includes('confirm=')) { return new URL(h, base).toString(); }
  }
  return null;
}

async function resolveDrive(url, headers, signal) {
  if (!isDriveHost(url)) { return null; }
  try {
    const { res, url: finalUrl } = await request(url, { headers: { ...headers }, signal });
    const chunks = []; let n = 0;
    for await (const c of res) { chunks.push(c); n += c.length; if (n > 1000000) { break; } }
    res.destroy();
    return confirmUrl(Buffer.concat(chunks).toString('utf8'), finalUrl);
  } catch { return null; }
}

module.exports = { isDriveHost, confirmUrl, resolveDrive };
