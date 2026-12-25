// Report Markdown: attachment links are stored as `att:ID` and shown in the UI via the wffile protocol.
// Rendering for display uses marked + DOMPurify (no script execution).
import DOMPurify from "dompurify";
import { Marked, marked } from "marked";
import { tablesToMarkdown } from "./pasteTable";

/** att:ID → display URL. */
export function attToUrl(md: string, toUrl: (id: string) => string): string {
  return md.replace(/\]\(att:([0-9a-fA-F-]+)\)/g, (_, id: string) => `](${toUrl(id)})`);
}

/** Display URL → att:ID (before saving). */
export function urlToAtt(md: string, toUrl: (id: string) => string): string {
  const sample = toUrl("__ID__");
  const [prefix, suffix] = sample.split("__ID__");
  if (!prefix) return md;
  const esc = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const re = new RegExp(`\\]\\(${esc(prefix)}([0-9a-fA-F-]+)${esc(suffix)}\\)`, "g");
  return md.replace(re, (_, id: string) => `](att:${id})`);
}

/**
 * URLs the sanitizer keeps: the standard DOMPurify list plus `wffile:`, which addresses attachments on Linux (without
 * it, images and file links would disappear from reports and notes).
 */
export const SAFE_URI = /^(?:(?:(?:f|ht)tps?|mailto|tel|wffile):|[^a-z]|[a-z+.-]+(?:[^a-z+.\-:]|$))/i;

/** Link protocols for the editors (Tiptap Link): attachments on Linux are `wffile://…`. */
export const LINK_PROTOCOLS = ["wffile"];

/** Never needed in a text, and dangerous in somebody else's: these could cover the app's own buttons or lead away from it. */
const FORBID_TAGS = ["style", "form", "button", "textarea", "select", "map", "area", "svg", "math", "dialog"];
const CLEAN = { ADD_ATTR: ["target"], ALLOWED_URI_REGEXP: SAFE_URI, FORBID_TAGS };

export function renderMarkdown(md: string): string {
  const html = marked.parse(md, { async: false, gfm: true, breaks: true }) as string;
  return DOMPurify.sanitize(html, CLEAN);
}

// User text (chat, steps, report): HTML in it is text ("fixed the <div> tag"), not markup. Only <u>…</u>, added by the
// "Underline" button, is kept.
const KEPT = /^<\/?u>$/i;
// Report: the core inserts expand markers <span data-wf="m|s:ID:0|1"></span>, which are kept.
const MARK = /^(<span data-wf="[ms]:\d+:[01]">|<\/span>)$/;
const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
const textRenderer = (kept: (tag: string) => boolean) =>
  new Marked({
    gfm: true,
    breaks: true,
    renderer: {
      html({ text }) {
        return text.replace(/<[^<>]*>|[^<]+|</g, (part) => (kept(part) ? part : esc(part)));
      },
    },
  });
const textMarked = textRenderer((p) => KEPT.test(p));
const reportMarked = textRenderer((p) => KEPT.test(p) || MARK.test(p));

/** Report: like renderText, but the core's expand markers are kept (attachToggles turns them into arrows). */
export function renderReport(md: string): string {
  const html = reportMarked.parse(tablesToMarkdown(md), { async: false }) as string;
  return DOMPurify.sanitize(html, { ...CLEAN, ADD_ATTR: ["target", "data-wf"] });
}

/** What an agent wrote, maybe on another computer: HTML in it is text, and nothing in it can look like a part of the app. */
export function renderAgent(md: string): string {
  const html = textMarked.parse(md, { async: false }) as string;
  return DOMPurify.sanitize(html, { ...CLEAN, FORBID_ATTR: ["style", "class", "id", "name"] });
}

/** Ready HTML by source text. The chat feed is rendered again on every visit and on every change, and parsing with
 *  cleaning is most of that work. Holds decrypted text, so it is emptied when the profile is locked. */
const rendered = new Map<string, string>();
const RENDERED_MAX = 1000;
export const forgetRendered = () => rendered.clear();

/** Markdown for user-typed text: HTML tags are shown as text; pasted tables (tabs, box borders) render
 *  as tables. */
export function renderText(md: string): string {
  const known = rendered.get(md);
  if (known !== undefined) return known;
  const raw = textMarked.parse(tablesToMarkdown(md), { async: false }) as string;
  const html = DOMPurify.sanitize(raw, CLEAN);
  if (rendered.size >= RENDERED_MAX) rendered.delete(rendered.keys().next().value!);
  rendered.set(md, html);
  return html;
}
