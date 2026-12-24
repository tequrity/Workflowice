// Third-party notices: checks the license of every component that ends up in a package and writes the notices those
// licenses require into THIRD-PARTY-NOTICES.txt. The file is committed, so builds (Windows included) only copy it.
//
//   node scripts/notices.mjs            fail on an unknown or incompatible license and on a stale file
//   node scripts/notices.mjs --update   write the file; looks up the licenses of new Android libraries in their POMs
//
// Sources: both Cargo.lock files (Linux, Windows and Android; build dependencies too, because some of them carry the C
// code that is compiled in, such as OpenSSL), the Rust standard library, the production npm packages, the icon and emoji
// data, and the Android libraries from app/gradle.lockfile.
import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { licenseProblem } from "./notices/policy.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = "THIRD-PARTY-NOTICES.txt";
const ANDROID_LICENSES = "scripts/notices/android.json";
const ANDROID_LOCK = "src-tauri/gen/android/app/gradle.lockfile";
const update = process.argv.includes("--update");

const read = (p) => readFileSync(join(root, p), "utf8");
const canonical = (id) => read(`scripts/notices/texts/${id}.txt`);
const byName = (a, b) => (a < b ? -1 : a > b ? 1 : 0);

/** @typedef {{ group: string, name: string, version: string, license: string, url: string, texts: string[] }} Component */
/** @type {Component[]} */
const components = [];
const problems = [];

function add(c) {
  const problem = licenseProblem(c.license);
  if (problem) problems.push(`${c.name} ${c.version}: ${problem}`);
  if (!c.texts.length) problems.push(`${c.name} ${c.version}: no license text (${c.license})`);
  components.push(c);
}

// The license file is missing from some packages. Then the notice is the standard text with the package's own authors.
function standardText(license, holder) {
  const id = ["MIT", "Apache-2.0", "BSD-3-Clause", "MPL-2.0"].find((l) => license.includes(l));
  if (!id) return [];
  const text = canonical(id);
  return [id === "MIT" || id === "BSD-3-Clause" ? `Copyright (c) ${holder}\n\n${text}` : text];
}

// Some packages only have a line such as "MIT OR Apache-2.0" in the file; no full license text is this short.
const orStandard = (texts, license, holder) =>
  texts.some((t) => t.length > 600) ? texts : [...texts, ...standardText(license, holder)];

const LICENSE_FILE = /^(un)?(licen[cs]e|copying|notice|copyright|patents)([-_.].*|s)?$/i;
const NOT_TEXT = /\.(rs|pm|py|js|ts|json|toml|spdx|html|svg)$/i;
// Directories whose contents are not compiled into anything.
const NOT_SHIPPED = new Set(["tests", "test", "examples", "benches", "docs", "assets", "external", "util", "target"]);

function licenseTexts(dir, skip = []) {
  const found = [];
  const walk = (d) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) {
        // "LICENSES/MIT.txt" of the REUSE convention
        if (/^licenses$/i.test(e.name)) found.push(...readdirSync(p).map((f) => join(p, f)));
        else if (!NOT_SHIPPED.has(e.name) && e.name !== "node_modules" && !skip.includes(relative(dir, p))) walk(p);
      } else if (LICENSE_FILE.test(e.name) && !NOT_TEXT.test(e.name)) found.push(p);
    }
  };
  walk(dir);
  return found.sort(byName).map((f) => readFileSync(f, "utf8"));
}

// ── Rust crates ──────────────────────────────────────────────────────────
const RUST_BUILDS = [
  ["src-tauri", "x86_64-unknown-linux-gnu"],
  ["src-tauri", "x86_64-pc-windows-msvc"],
  ["src-tauri", "aarch64-linux-android"],
  ["server", "x86_64-unknown-linux-gnu"],
];
// Sources in a crate that its default build does not use.
const UNUSED_IN_CRATE = { "libdbus-sys": ["vendor"] };

function rustCrates() {
  const crates = new Map();
  for (const [dir, target] of RUST_BUILDS) {
    const meta = JSON.parse(
      execFileSync("cargo", ["metadata", "--format-version=1", "--locked", `--filter-platform=${target}`], {
        cwd: join(root, dir),
        maxBuffer: 1 << 28,
        stdio: ["ignore", "pipe", "inherit"],
      }),
    );
    const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
    const packages = new Map(meta.packages.map((p) => [p.id, p]));
    const seen = new Set();
    const queue = [meta.resolve.root];
    while (queue.length) {
      const id = queue.pop();
      if (seen.has(id)) continue;
      seen.add(id);
      for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind !== "dev")) queue.push(d.pkg);
      const p = packages.get(id);
      if (p.source) crates.set(`${p.name} ${p.version}`, p); // without a source it is our own crate
    }
  }
  for (const p of crates.values()) {
    const license = (p.license ?? "").replace(/\s*\/\s*/g, " OR ");
    const texts = licenseTexts(dirname(p.manifest_path), UNUSED_IN_CRATE[p.name]);
    const holder = p.authors.map((a) => a.replace(/\s*<.*>/, "")).join(", ") || `the ${p.name} authors`;
    // Microsoft's loader is linked from the crate, which does not carry its license.
    if (p.name === "webview2-com-sys") texts.push(...standardText(license, holder), canonical("WebView2Loader"));
    add({
      group: "Rust crates",
      name: p.name,
      version: p.version,
      license: p.name === "webview2-com-sys" ? `${license} AND BSD-3-Clause` : license,
      url: `https://crates.io/crates/${p.name}/${p.version}`,
      texts: orStandard(texts, license, holder),
    });
  }
}

// The notices of the standard library come with the pinned toolchain as an HTML page.
function rustStd() {
  const cwd = root;
  const sysroot = execFileSync("rustc", ["--print", "sysroot"], { cwd, encoding: "utf8" }).trim();
  const version = execFileSync("rustc", ["--version"], { cwd, encoding: "utf8" }).split(" ")[1];
  const html = readFileSync(join(sysroot, "share/doc/rust/COPYRIGHT-library.html"), "utf8");
  const plain = (s) =>
    s
      .replace(/<[^>]*>/g, "")
      .replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(Number(n)))
      .replace(/&lt;/g, "<")
      .replace(/&gt;/g, ">")
      .replace(/&quot;/g, '"')
      .replace(/&amp;/g, "&")
      .trim();
  add({
    group: "Rust standard library",
    name: "std",
    version,
    license: "(MIT OR Apache-2.0) AND Unicode-3.0",
    url: "https://github.com/rust-lang/rust",
    texts: [
      `Copyright (c) The Rust Project Developers (see https://thanks.rust-lang.org)\n\n${canonical("MIT")}`,
      readFileSync(join(sysroot, "share/doc/rust/licenses/Unicode-3.0.txt"), "utf8"), // character tables
    ],
  });
  for (const part of html.split("<h3>📦 ").slice(1)) {
    const [, name, v] = /^(.+?)-(\d+\.\d+\.\d+[^<]*)<\/h3>/.exec(part);
    const license = plain(/<b>License:<\/b>([^\n]*)/.exec(part)[1]).replace(/\s*\/\s*/g, " OR ");
    const authors = plain(/<b>Authors:<\/b>([^\n]*)/.exec(part)?.[1] ?? "").replace(/\s*<[^>]*>/g, "");
    const texts = [...part.matchAll(/<pre>([\s\S]*?)<\/pre>/g)].map((m) => plain(m[1]));
    add({
      group: "Rust standard library",
      name,
      version: v,
      license,
      url: `https://crates.io/crates/${name}/${v}`,
      texts: orStandard(texts, license, authors || `the ${name} authors`),
    });
  }
}

// ── npm packages, fonts, icons and emoji ─────────────────────────────────
// Development packages whose data is generated into the app (scripts/gen-icons.mjs).
const BUNDLED_DATA = ["lucide-static", "@tabler/icons", "emojibase-data"];

function npmPackages() {
  const { packages } = JSON.parse(read("package-lock.json"));
  for (const [path, entry] of Object.entries(packages)) {
    const name = path.replace(/^.*node_modules\//, "");
    if (!path || ((entry.dev || entry.devOptional) && !BUNDLED_DATA.includes(name))) continue;
    const dir = join(root, path);
    if (!existsSync(dir)) {
      problems.push(`${name} ${entry.version}: not installed — run npm ci`);
      continue;
    }
    const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    const license = typeof pkg.license === "string" ? pkg.license : "";
    const spdx = join(dir, "LICENSE.spdx");
    const holder =
      (existsSync(spdx) && /PackageCopyrightText:\s*(.+)/.exec(readFileSync(spdx, "utf8"))?.[1]) ||
      (typeof pkg.author === "string" ? pkg.author.replace(/\s*<.*>/, "") : pkg.author?.name) ||
      `the ${name} authors`;
    const texts = licenseTexts(dir);
    add({
      group: name.startsWith("@fontsource/")
        ? "Fonts"
        : BUNDLED_DATA.includes(name)
          ? "Icons and emoji"
          : "npm packages",
      name,
      version: pkg.version,
      license,
      url: `https://www.npmjs.com/package/${name}/v/${pkg.version}`,
      texts: orStandard(texts, license, holder),
    });
  }
}

// The words two people compare when they pair devices (direct/src/remote/words.txt): the English list of BIP-39.
function wordList() {
  add({
    group: "Data",
    name: "BIP-39 English word list",
    version: "1",
    license: "MIT",
    url: "https://github.com/bitcoin/bips/blob/master/bip-0039/english.txt",
    texts: standardText("MIT", "Marek Palatinus, Pavol Rusnak, Aaron Voisine, Sean Bowe"),
  });
}

// ── Android libraries ────────────────────────────────────────────────────
const MAVEN = ["https://dl.google.com/android/maven2", "https://repo.maven.apache.org/maven2"];
const POM_LICENSES = [
  [/apache\.org\/licenses\/LICENSE-2\.0/i, "Apache-2.0"],
  [/opensource\.org\/licenses\/MIT/i, "MIT"],
  [/opensource\.org\/licenses\/BSD-3-Clause/i, "BSD-3-Clause"],
];

async function pomLicense(group, artifact, version) {
  for (const repo of MAVEN) {
    const base = `${repo}/${group.replaceAll(".", "/")}/${artifact}/${version}/${artifact}-${version}.pom`;
    const res = await fetch(base);
    if (!res.ok) continue;
    const pom = await res.text();
    const urls = [...pom.matchAll(/<license>[\s\S]*?<\/license>/g)].map(
      (m) => /<url>\s*(.*?)\s*<\/url>/.exec(m[0])?.[1],
    );
    if (urls.length)
      return urls.map((u) => POM_LICENSES.find(([re]) => re.test(u ?? ""))?.[1] ?? `LicenseRef-${u}`).join(" AND ");
    const parent = /<parent>[\s\S]*?<\/parent>/.exec(pom)?.[0];
    const tag = (t) => new RegExp(`<${t}>(.*?)</${t}>`).exec(parent)?.[1];
    return parent ? pomLicense(tag("groupId"), tag("artifactId"), tag("version")) : "";
  }
  return "";
}

async function androidLibraries() {
  // "group:artifact:version=configurations"
  const locked = read(ANDROID_LOCK)
    .split("\n")
    .map((l) => /^([^#:]+:[^:]+:[^=]+)=/.exec(l)?.[1])
    .filter(Boolean)
    .sort(byName);
  const known = JSON.parse(read(ANDROID_LICENSES));
  if (update) {
    const licenses = {};
    for (const c of locked) licenses[c] = known.licenses[c] ?? (await pomLicense(...c.split(":")));
    known.licenses = licenses;
    writeFileSync(join(root, ANDROID_LICENSES), JSON.stringify(known, null, 2) + "\n");
  }
  for (const c of locked) {
    const [group, artifact, version] = c.split(":");
    const license = known.licenses[c];
    if (license === undefined) {
      problems.push(`${c}: its license is not recorded in ${ANDROID_LICENSES}`);
      continue;
    }
    // Notices that some libraries carry in addition to the standard text, and code with another license inside them.
    const own = (known.texts[`${group}:${artifact}`] ?? []).map(canonical);
    const holder = `the ${artifact} authors`;
    add({
      group: "Android libraries",
      name: `${group}:${artifact}`,
      version,
      license,
      url: `https://mvnrepository.com/artifact/${group}/${artifact}/${version}`,
      texts: own.length && !license.includes("Apache-2.0") ? own : [...standardText(license, holder), ...own],
    });
  }
}

// ── Output ───────────────────────────────────────────────────────────────
const GROUPS = [
  ["Fonts", "bundled in the interface of the app"],
  ["Icons and emoji", "data bundled in the interface of the app"],
  ["Data", "built into the app"],
  ["npm packages", "bundled in the interface of the app"],
  ["Rust crates", "the app and the sync server; not every crate is in every package"],
  ["Rust standard library", "linked into the app and the sync server"],
  ["Android libraries", "only in the Android app"],
];

function render() {
  const rule = "=".repeat(80);
  const lines = [
    "THIRD-PARTY NOTICES",
    "",
    "Workflowice is licensed under AGPL-3.0-only. It contains the third-party components",
    "listed below, which keep their own licenses. The same file ships with every package,",
    "so it also lists components that are only in the packages for other platforms.",
    "The source code of each component is available at its address.",
    "",
    "Generated by scripts/notices.mjs (./Workflowice.sh check-licenses --update); do not edit.",
  ];
  const texts = new Map();
  for (const [group, note] of GROUPS) {
    const list = components
      .filter((c) => c.group === group)
      .sort((a, b) => byName(a.name, b.name) || byName(a.version, b.version));
    lines.push("", rule, `${group} (${note})`, rule, "");
    for (const c of list) {
      lines.push(`${c.name} ${c.version} — ${c.license}`, `    ${c.url}`);
      for (const raw of c.texts) {
        const text = raw
          .replace(/^﻿/, "")
          .replace(/\r\n?/g, "\n")
          .replace(/[ \t]+$/gm, "")
          .replace(/^\n+|\s+$/g, "");
        if (!text) continue;
        const key = text.replace(/\s+/g, " ").trim();
        const entry = texts.get(key) ?? { text, users: new Set() };
        entry.users.add(`${c.name} ${c.version}`);
        texts.set(key, entry);
      }
    }
  }
  lines.push("", rule, "License texts and copyright notices", rule);
  for (const { text, users } of texts.values())
    lines.push("", "-".repeat(80), `Applies to: ${[...users].join(", ")}`, "", text);
  return lines.join("\n") + "\n";
}

rustCrates();
rustStd();
npmPackages();
wordList();
await androidLibraries();

if (problems.length) {
  for (const p of problems) console.error(`✗ ${p}`);
  console.error(`Allowed licenses are listed in scripts/notices/policy.mjs.`);
  process.exit(1);
}
const content = render();
if (update) writeFileSync(join(root, OUT), content);
else if (!existsSync(join(root, OUT)) || read(OUT) !== content) {
  console.error(`✗ ${OUT} does not match the dependencies. Run: ./Workflowice.sh check-licenses --update`);
  process.exit(1);
}
console.log(`✓ ${basename(OUT)}: ${components.length} components, all licenses are compatible with AGPL-3.0`);
