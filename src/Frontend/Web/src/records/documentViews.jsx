import React, { useMemo } from "react";
import { S } from "./recordStyles.js";
import { DEFAULT_STRUCT_MAX_DEPTH, DEFAULT_STRUCT_MAX_NODES } from "./recordModels.js";
const rawNumber=Symbol("rawNumber");
const unsafeAlias=Symbol("unsafeAlias");

function normalizeRelativePath(basePath, relHref) {
  const cleanHref = String(relHref || '').split('#')[0].split('?')[0].trim();
  if (!cleanHref || cleanHref.startsWith('/')) return null;
  const baseParts = String(basePath || '')
    .replace(/\\/g, '/')
    .split('/')
    .filter(Boolean);
  if (baseParts.length > 0) baseParts.pop();
  const relParts = cleanHref.replace(/\\/g, '/').split('/');
  const stack = [...baseParts];
  for (let i = 0; i < relParts.length; i += 1) {
    const seg = relParts[i];
    if (!seg || seg === '.') continue;
    if (seg === '..') {
      if (stack.length === 0) return null;
      stack.pop();
    } else {
      stack.push(seg);
    }
  }
  return stack.join('/');
}

export function sanitizeSafeExternalUrl(rawUrl) {
  const trimmed = String(rawUrl || '').trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed);
    if (!parsed.username && !parsed.password && (parsed.protocol === 'https:' || parsed.protocol === 'http:')) {
      return parsed.href;
    }
    return null;
  } catch {
    return null;
  }
}

export function extractTrustedRepoCommit(wf) {
  if (!wf || typeof wf !== 'object') return null;
  const src = wf.source && typeof wf.source === 'object' ? wf.source : {};
  const repoRaw = src.repo_url || src.repository || src.repo || wf.repo_url || '';
  const commitRaw = src.commit || src.source_commit || wf.source_commit || '';
  const commit = String(commitRaw || '').trim();
  if (!/^[0-9a-fA-F]{7,40}$/.test(commit)) return null;
  try {
    const parsed = new URL(String(repoRaw || '').trim());
    if (parsed.protocol !== 'https:' || parsed.username || parsed.password || parsed.search || parsed.hash) return null;
    const base = parsed.href.replace(/\.git$/i, '').replace(/\/+$/, '');
    return { repoBase: base, commit };
  } catch {
    return null;
  }
}

function resolveSafeLink(href, linkCtx) {
  const raw = String(href || '').trim();
  if (!raw) return { kind: 'strip' };
  const lower = raw.toLowerCase();
  if (
    lower.startsWith('javascript:') ||
    lower.startsWith('data:') ||
    lower.startsWith('vbscript:') ||
    lower.startsWith('file:')
  ) {
    return { kind: 'strip' };
  }
  if (lower.startsWith('https://') || lower.startsWith('http://')) {
    const safe = sanitizeSafeExternalUrl(raw);
    return safe ? { kind: 'external', href: safe } : { kind: 'strip' };
  }
  const normalized = normalizeRelativePath(linkCtx.currentDocPath || '', raw);
  const directKey = raw.split('#')[0].split('?')[0].replace(/^\.\//, '');
  const docs = linkCtx.documents || [];
  const matched = docs.find((d) => {
    const p = String(d.path || '').replace(/\\/g, '/').replace(/^\.\//, '');
    return (
      (normalized && p === normalized) ||
      p === directKey ||
      String(d.id || '') === directKey
    );
  });
  if (matched) {
    return { kind: 'document', doc: matched };
  }
  if (normalized && linkCtx.trustedRepo) {
    const encodedPath = normalized
      .split('/')
      .map((s) => encodeURIComponent(s))
      .join('/');
    return {
      kind: 'external',
      href: `${linkCtx.trustedRepo.repoBase}/blob/${encodeURIComponent(linkCtx.trustedRepo.commit)}/${encodedPath}`,
      pinnedGit: true,
    };
  }
  return { kind: 'strip' };
}

function renderInlineMarkdown(text, linkCtx, keyPrefix) {
  const nodes = [];
  const str = String(text || '');
  let pos = 0;
  let idx = 0;
  const tokenRe = /(`[^`\n]+`|!\[([^\]]*)\]\(([^)\s]+)\)|\[([^\]]+)\]\(([^)\s]+)\)|\*\*([^*]+)\*\*|~~([^~]+)~~|\*([^*\n]+)\*)/g;
  let match;
  while ((match = tokenRe.exec(str)) !== null) {
    if (match.index > pos) {
      nodes.push(str.slice(pos, match.index));
    }
    const full = match[0];
    const k = `${keyPrefix}-${idx++}`;
    if (full.startsWith('`')) {
      nodes.push(<code key={k}>{full.slice(1, -1)}</code>);
    } else if (full.startsWith('![')) {
      const alt = match[2] || '無替代文字';
      nodes.push(
        <span key={k} data-image-alt="true">
          {`[圖片：${alt}]`}
        </span>
      );
    } else if (full.startsWith('[')) {
      const label = match[4];
      const href = match[5];
      const resolved = resolveSafeLink(href, linkCtx);
      if (resolved.kind === 'document') {
        nodes.push(
          <button
            key={k}
            type="button"
            onClick={() => linkCtx.onOpenDocument && linkCtx.onOpenDocument(resolved.doc)}
          >
            {label}
          </button>
        );
      } else if (resolved.kind === 'external') {
        nodes.push(
          <a key={k} href={resolved.href} target="_blank" rel="noopener noreferrer">
            {resolved.pinnedGit ? `${label} (Git 固定版本)` : label}
          </a>
        );
      } else {
        nodes.push(<span key={k}>{label}</span>);
      }
    } else if (full.startsWith('**')) {
      nodes.push(<strong key={k}>{match[6]}</strong>);
    } else if (full.startsWith('~~')) {
      nodes.push(<del key={k}>{match[7]}</del>);
    } else if (full.startsWith('*')) {
      nodes.push(<em key={k}>{match[8]}</em>);
    }
    pos = match.index + full.length;
  }
  if (pos < str.length) {
    nodes.push(str.slice(pos));
  }
  return nodes;
}

function parseTableRow(line) {
  const trimmed = line.trim().replace(/^\|/, '').replace(/\|$/, '');
  return trimmed.split('|').map((cell) => cell.trim());
}

function isTableSeparator(line) {
  const trimmed = line.trim();
  if (!trimmed.includes('|')) return false;
  const cells = parseTableRow(trimmed);
  return cells.length > 0 && cells.every((c) => /^:?-{3,}:?$/.test(c));
}

export function SafeMarkdownView({ content, linkCtx }) {
  const blocks = useMemo(() => {
    const lines = String(content || '').replace(/\r\n/g, '\n').split('\n');
    const out = [];
    let i = 0;

    while (i < lines.length) {
      const line = lines[i];

      if (!line.trim()) {
        i += 1;
        continue;
      }

      if (/^```/.test(line.trim())) {
        const lang = line.trim().slice(3).trim();
        const codeLines = [];
        i += 1;
        while (i < lines.length && !/^```/.test(lines[i].trim())) {
          codeLines.push(lines[i]);
          i += 1;
        }
        i += 1;
        out.push({ type: 'code', lang, text: codeLines.join('\n') });
        continue;
      }

      if (/^(\*{3,}|-{3,}|_{3,})\s*$/.test(line.trim())) {
        out.push({ type: 'hr' });
        i += 1;
        continue;
      }

      const hMatch = /^(#{1,6})\s+(.*)$/.exec(line);
      if (hMatch) {
        out.push({ type: 'heading', level: hMatch[1].length, text: hMatch[2] });
        i += 1;
        continue;
      }

      if (line.includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1])) {
        const headers = parseTableRow(line);
        const rows = [];
        i += 2;
        while (i < lines.length && lines[i].trim() && lines[i].includes('|')) {
          rows.push(parseTableRow(lines[i]));
          i += 1;
        }
        out.push({ type: 'table', headers, rows });
        continue;
      }

      if (/^>\s?/.test(line)) {
        const quoteLines = [];
        while (i < lines.length && /^>\s?/.test(lines[i])) {
          quoteLines.push(lines[i].replace(/^>\s?/, ''));
          i += 1;
        }
        out.push({ type: 'blockquote', text: quoteLines.join('\n') });
        continue;
      }

      if (/^\s*[-*+]\s+/.test(line)) {
        const items = [];
        while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) {
          const itemText = lines[i].replace(/^\s*[-*+]\s+/, '');
          const cbMatch = /^\[( |x|X)\]\s+(.*)$/.exec(itemText);
          if (cbMatch) {
            items.push({
              checked: cbMatch[1].toLowerCase() === 'x',
              isTask: true,
              text: cbMatch[2],
            });
          } else {
            items.push({ isTask: false, text: itemText });
          }
          i += 1;
        }
        out.push({ type: 'ul', items });
        continue;
      }

      if (/^\s*\d+\.\s+/.test(line)) {
        const items = [];
        while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
          items.push({ text: lines[i].replace(/^\s*\d+\.\s+/, '') });
          i += 1;
        }
        out.push({ type: 'ol', items });
        continue;
      }

      const paraLines = [];
      while (
        i < lines.length &&
        lines[i].trim() &&
        !/^```/.test(lines[i].trim()) &&
        !/^(#{1,6})\s+/.test(lines[i]) &&
        !/^>\s?/.test(lines[i]) &&
        !/^\s*[-*+]\s+/.test(lines[i]) &&
        !/^\s*\d+\.\s+/.test(lines[i]) &&
        !/^(\*{3,}|-{3,}|_{3,})\s*$/.test(lines[i].trim())
      ) {
        if (lines[i].includes('|') && i + 1 < lines.length && isTableSeparator(lines[i + 1])) {
          break;
        }
        paraLines.push(lines[i]);
        i += 1;
      }
      out.push({ type: 'p', text: paraLines.join('\n') });
    }
    return out;
  }, [content]);

  return (
    <div data-safe-markdown="true">
      {blocks.map((b, idx) => {
        const key = `md-${idx}`;
        if (b.type === 'hr') return <hr key={key} />;
        if (b.type === 'code') {
          return (
            <pre key={key}>
              <code>{b.text}</code>
            </pre>
          );
        }
        if (b.type === 'heading') {
          const Tag = `h${Math.min(6, Math.max(1, b.level))}`;
          return <Tag key={key}>{renderInlineMarkdown(b.text, linkCtx, key)}</Tag>;
        }
        if (b.type === 'blockquote') {
          return (
            <blockquote key={key}>
              {renderInlineMarkdown(b.text, linkCtx, key)}
            </blockquote>
          );
        }
        if (b.type === 'ul') {
          return (
            <ul key={key}>
              {b.items.map((item, j) => (
                <li key={`${key}-li-${j}`}>
                  {item.isTask ? (
                    <span aria-label={item.checked ? '已完成' : '未完成'}>
                      {item.checked ? '☑ ' : '☐ '}
                    </span>
                  ) : null}
                  {renderInlineMarkdown(item.text, linkCtx, `${key}-li-${j}`)}
                </li>
              ))}
            </ul>
          );
        }
        if (b.type === 'ol') {
          return (
            <ol key={key}>
              {b.items.map((item, j) => (
                <li key={`${key}-oli-${j}`}>
                  {renderInlineMarkdown(item.text, linkCtx, `${key}-oli-${j}`)}
                </li>
              ))}
            </ol>
          );
        }
        if (b.type === 'table') {
          return (
            <table key={key}>
              <thead>
                <tr>
                  {b.headers.map((h, hIdx) => (
                    <th key={`${key}-h-${hIdx}`}>
                      {renderInlineMarkdown(h, linkCtx, `${key}-h-${hIdx}`)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {b.rows.map((row, rIdx) => (
                  <tr key={`${key}-r-${rIdx}`}>
                    {b.headers.map((_, cIdx) => (
                      <td key={`${key}-r-${rIdx}-c-${cIdx}`}>
                        {renderInlineMarkdown(row[cIdx] || '', linkCtx, `${key}-c-${rIdx}-${cIdx}`)}
                      </td>
                    ))}
                  </tr>
                ))}
              </tbody>
            </table>
          );
        }
        return <p key={key}>{renderInlineMarkdown(b.text, linkCtx, key)}</p>;
      })}
    </div>
  );
}

export function parseJsonWithDiagnostics(text) {
  const warnings = [];
  const src = String(text || '');
  let i = 0;
  const len = src.length;

  function skipWs() {
    while (i < len && (src[i] === ' ' || src[i] === '\t' || src[i] === '\n' || src[i] === '\r')) {
      i += 1;
    }
  }

  function parseString() {
    if (src[i] !== '"') throw new Error(`位置 ${i} 預期字串起始引號`);
    let start = i;
    i += 1;
    while (i < len) {
      const ch = src[i];
      if (ch === '\\') {
        i += 2;
        continue;
      }
      if (ch === '"') {
        i += 1;
        return JSON.parse(src.slice(start, i));
      }
      if (ch.charCodeAt(0) < 0x20) {
        throw new Error(`位置 ${i} 含未跳脫控制字元`);
      }
      i += 1;
    }
    throw new Error('字串未閉合');
  }

  function parseNumber() {
    const start = i;
    if (src[i] === '-') i += 1;
    if (src[i] === '0') {
      i += 1;
    } else if (src[i] >= '1' && src[i] <= '9') {
      while (i < len && src[i] >= '0' && src[i] <= '9') i += 1;
    } else {
      throw new Error(`位置 ${i} 數字格式錯誤`);
    }
    let isFloat = false;
    if (src[i] === '.') {
      isFloat = true;
      i += 1;
      if (!(src[i] >= '0' && src[i] <= '9')) throw new Error(`位置 ${i} 小數點後缺少數字`);
      while (i < len && src[i] >= '0' && src[i] <= '9') i += 1;
    }
    if (src[i] === 'e' || src[i] === 'E') {
      isFloat = true;
      i += 1;
      if (src[i] === '+' || src[i] === '-') i += 1;
      if (!(src[i] >= '0' && src[i] <= '9')) throw new Error(`位置 ${i} 指數缺少數字`);
      while (i < len && src[i] >= '0' && src[i] <= '9') i += 1;
    }
    const raw = src.slice(start, i);
    if (!isFloat) {
      const num = Number(raw);
      if (!Number.isSafeInteger(num) || String(num) !== raw) {
        return { [rawNumber]: raw };
      }
      return num;
    }
    return Number(raw);
  }

  function parseValue(path) {
    skipWs();
    if (i >= len) throw new Error('JSON 意外結束');
    const ch = src[i];
    if (ch === '"') return parseString();
    if (ch === '{') return parseObject(path);
    if (ch === '[') return parseArray(path);
    if (ch === 't' && src.slice(i, i + 4) === 'true') {
      i += 4;
      return true;
    }
    if (ch === 'f' && src.slice(i, i + 5) === 'false') {
      i += 5;
      return false;
    }
    if (ch === 'n' && src.slice(i, i + 4) === 'null') {
      i += 4;
      return null;
    }
    if (ch === '-' || (ch >= '0' && ch <= '9')) return parseNumber();
    throw new Error(`位置 ${i} 遇到不合法字元 "${ch}"`);
  }

  function parseArray(path) {
    i += 1;
    const arr = [];
    skipWs();
    if (src[i] === ']') {
      i += 1;
      return arr;
    }
    let idx = 0;
    while (i < len) {
      arr.push(parseValue(`${path}[${idx}]`));
      idx += 1;
      skipWs();
      if (src[i] === ']') {
        i += 1;
        return arr;
      }
      if (src[i] !== ',') throw new Error(`位置 ${i} 陣列缺少逗號或結束括號`);
      i += 1;
    }
    throw new Error('陣列未閉合');
  }

  function parseObject(path) {
    i += 1;
    const obj = Object.create(null);
    const seen = new Set();
    skipWs();
    if (src[i] === '}') {
      i += 1;
      return obj;
    }
    while (i < len) {
      skipWs();
      const key = parseString();
      if (seen.has(key)) {
        warnings.push(`偵測到重複鍵名：${path}.${key}`);
      }
      seen.add(key);
      skipWs();
      if (src[i] !== ':') throw new Error(`位置 ${i} 預期冒號`);
      i += 1;
      const val = parseValue(`${path}.${key}`);
      obj[key] = val;
      skipWs();
      if (src[i] === '}') {
        i += 1;
        return obj;
      }
      if (src[i] !== ',') throw new Error(`位置 ${i} 物件缺少逗號或結束括號`);
      i += 1;
    }
    throw new Error('物件未閉合');
  }

  try {
    const value = parseValue('$');
    skipWs();
    if (i < len) {
      throw new Error(`位置 ${i} 存在多餘內容`);
    }
    return { ok: true, value, warnings, error: null };
  } catch (err) {
    return {
      ok: false,
      value: null,
      warnings,
      error: err && err.message ? err.message : 'JSON 解析失敗',
    };
  }
}

function parseYamlScalar(raw, anchors, warnings) {
  const val = raw.trim();
  if (!val || val === 'null' || val === '~') return null;
  if (val === 'true') return true;
  if (val === 'false') return false;
  if (val.startsWith('*')) {
    const aliasName = val.slice(1).trim();
    if (!Object.prototype.hasOwnProperty.call(anchors, aliasName)) {
      warnings.push(`無法安全解析的 YAML 別名：*${aliasName}`);
      return { [unsafeAlias]: val };
    }
    return anchors[aliasName];
  }
  if (val.startsWith('&')) {
    const sp = val.indexOf(' ');
    if (sp > 1) {
      const anchorName = val.slice(1, sp);
      const inner = parseYamlScalar(val.slice(sp + 1), anchors, warnings);
      anchors[anchorName] = inner;
      return inner;
    }
    warnings.push(`無法安全解析的 YAML 錨點：${val}`);
    return val;
  }
  if ((val.startsWith('"') && val.endsWith('"')) || (val.startsWith("'") && val.endsWith("'"))) {
    return val.slice(1, -1);
  }
  if (/^-?\d+$/.test(val)) {
    const num = Number(val);
    if (!Number.isSafeInteger(num) || String(num) !== val) {
      return { [rawNumber]: val };
    }
    return num;
  }
  if (/^-?\d+\.\d+$/.test(val)) {
    return Number(val);
  }
  return val;
}

export function parseYamlWithDiagnostics(text) {
  const warnings = [];
  const anchors = Object.create(null);
  const rawLines = String(text || '').replace(/\r\n/g, '\n').split('\n');
  const lines = [];
  for (let idx = 0; idx < rawLines.length; idx += 1) {
    const line = rawLines[idx];
    if (!line.trim() || line.trim().startsWith('#')) continue;
    const indent = line.match(/^(\s*)/)[1].length;
    if (line.slice(0, indent).includes('\t')) {
      return { ok: false, value: null, warnings, error: `第 ${idx + 1} 行縮排包含 Tab，YAML 結構不合法` };
    }
    lines.push({ indent, text: line.trim(), lineNo: idx + 1 });
  }
  if (lines.length === 0) return { ok: true, value: null, warnings, error: null };

  let pos = 0;

  function parseBlock(minIndent, path) {
    if (pos >= lines.length) return null;
    if (lines[pos].text.startsWith('- ') || lines[pos].text === '-') {
      const arr = [];
      const baseIndent = lines[pos].indent;
      while (pos < lines.length && lines[pos].indent === baseIndent) {
        const cur = lines[pos];
        if (!(cur.text.startsWith('- ') || cur.text === '-')) break;
        const rest = cur.text === '-' ? '' : cur.text.slice(2).trim();
        pos += 1;
        if (!rest) {
          if (pos < lines.length && lines[pos].indent > baseIndent) {
            arr.push(parseBlock(lines[pos].indent, `${path}[${arr.length}]`));
          } else {
            arr.push(null);
          }
        } else if (rest.includes(': ') && !rest.startsWith('"') && !rest.startsWith("'")) {
          const colonIdx = rest.indexOf(':');
          const k = rest.slice(0, colonIdx).trim();
          const vRaw = rest.slice(colonIdx + 1).trim();
          const itemObj = Object.create(null);
          itemObj[k]=vRaw ? parseYamlScalar(vRaw, anchors, warnings) : null;
          if (pos < lines.length && lines[pos].indent > baseIndent) {
            const extra = parseBlock(lines[pos].indent, `${path}[${arr.length}]`);
            if (extra && typeof extra === 'object' && !Array.isArray(extra)) {
              Object.keys(extra).forEach((ek) => {
                if (Object.prototype.hasOwnProperty.call(itemObj, ek)) {
                  warnings.push(`偵測到重複鍵名：${path}[${arr.length}].${ek}`);
                }
                itemObj[ek] = extra[ek];
              });
            }
          }
          arr.push(itemObj);
        } else {
          arr.push(parseYamlScalar(rest, anchors, warnings));
        }
      }
      return arr;
    }

    const obj = Object.create(null);
    const seen = new Set();
    const baseIndent = lines[pos].indent;
    while (pos < lines.length && lines[pos].indent === baseIndent) {
      const cur = lines[pos];
      if (cur.text.startsWith('- ')) break;
      const colonIdx = cur.text.indexOf(':');
      if (colonIdx <= 0) {
        throw new Error(`第 ${cur.lineNo} 行缺少鍵值冒號分隔`);
      }
      const key = cur.text.slice(0, colonIdx).trim();
      const rest = cur.text.slice(colonIdx + 1).trim();
      if (key === '<<') {
        warnings.push(`第 ${cur.lineNo} 行包含不安全合併別名鍵 (<<)，請核對原文`);
      }
      if (seen.has(key)) {
        warnings.push(`偵測到重複鍵名：${path}.${key}`);
      }
      seen.add(key);
      pos += 1;
      if (rest === '|' || rest === '>') {
        const blockLines = [];
        const blockIndent = pos < lines.length ? lines[pos].indent : baseIndent + 2;
        while (pos < lines.length && lines[pos].indent >= blockIndent) {
          blockLines.push(lines[pos].text);
          pos += 1;
        }
        obj[key] = blockLines.join(rest === '|' ? '\n' : ' ');
      } else if (rest) {
        obj[key] = parseYamlScalar(rest, anchors, warnings);
      } else if (pos < lines.length && lines[pos].indent > baseIndent) {
        obj[key] = parseBlock(lines[pos].indent, `${path}.${key}`);
      } else {
        obj[key] = null;
      }
    }
    return obj;
  }

  try {
    const value = parseBlock(lines[0].indent, '$');
    if (pos < lines.length) {
      warnings.push(`第 ${lines[pos].lineNo} 行起有未完全解析的結構，請參考原文`);
    }
    return { ok: true, value, warnings, error: null };
  } catch (err) {
    return {
      ok: false,
      value: null,
      warnings,
      error: err && err.message ? err.message : 'YAML 解析失敗',
    };
  }
}

export function StructuredValueTree({ value, maxDepth = DEFAULT_STRUCT_MAX_DEPTH, maxNodes = DEFAULT_STRUCT_MAX_NODES }) {
  const counter = { count: 0, truncated: false };

  function renderNode(val, depth, keyPath) {
    if (counter.count >= maxNodes) {
      counter.truncated = true;
      return <span key={keyPath} style={S.muted}>…（已達結構展開上限）</span>;
    }
    counter.count += 1;

    if (val === null) return <span key={keyPath} style={{ color: '#64748b' }}>null</span>;
    if (val === undefined) return <span key={keyPath} style={{ color: '#64748b' }}>undefined</span>;
    if (typeof val === 'boolean') {
      return <span key={keyPath} style={{ color: '#7c3aed', fontWeight: 600 }}>{String(val)}</span>;
    }
    if (typeof val === 'number') {
      return <span key={keyPath} style={{ color: '#0369a1' }}>{String(val)}</span>;
    }
    if (typeof val === 'string') {
      return <span key={keyPath} style={{ color: '#166534' }}>{JSON.stringify(val)}</span>;
    }
    if (val && typeof val === 'object' && typeof val[rawNumber] === 'string') {
      return (
        <span key={keyPath} style={{ color: '#0369a1', fontWeight: 600 }} title="完整保留大整數">
          {val[rawNumber]}
        </span>
      );
    }
    if (val && typeof val === 'object' && typeof val[unsafeAlias] === 'string') {
      return <span key={keyPath} style={{ color: '#b91c1c' }}>{val[unsafeAlias]}</span>;
    }

    if (depth >= maxDepth) {
      counter.truncated = true;
      return (
        <span key={keyPath} style={S.muted}>
          {Array.isArray(val) ? `[陣列 ${val.length} 項，已達展開深度上限]` : `{物件 ${Object.keys(val).length} 欄，已達展開深度上限}`}
        </span>
      );
    }

    if (Array.isArray(val)) {
      if (val.length === 0) return <span key={keyPath}>[]</span>;
      return (
        <ul key={keyPath} style={{ margin: '2px 0 2px 16px', padding: 0 }}>
          {boundedChildren(val, (item, idx) => (
            <li key={`${keyPath}-${idx}`} style={{ listStyle: 'disc', fontSize: '12px' }}>
              {renderNode(item, depth + 1, `${keyPath}[${idx}]`)}
            </li>
          ))}
        </ul>
      );
    }

    const entries = Object.entries(val);
    if (entries.length === 0) return <span key={keyPath}>{'{}'}</span>;
    return (
      <div key={keyPath} style={{ marginLeft: depth === 0 ? 0 : '14px' }}>
        {boundedChildren(entries, ([k, v]) => (
          <div key={`${keyPath}.${k}`} style={{ fontSize: '12px', marginBottom: '2px' }}>
            <strong style={{ color: '#0f172a' }}>{k}: </strong>
            {renderNode(v, depth + 1, `${keyPath}.${k}`)}
          </div>
        ))}
      </div>
    );
  }

  function boundedChildren(items, render) {
    const children=[];
    for(let index=0;index<items.length;index++) {
      if(counter.count>=maxNodes){ counter.truncated=true; break; }
      children.push(render(items[index],index));
    }
    return children;
  }
  const tree = renderNode(value, 0, '$');
  return (
    <div>
      {tree}
      {counter.truncated ? (
        <div style={{ ...S.alertWarn, marginTop: '8px' }}>
          結構檢視已套用展開上限（節點或深度限制），可切換至原文或下載檢視完整內容。
        </div>
      ) : null}
    </div>
  );
}
