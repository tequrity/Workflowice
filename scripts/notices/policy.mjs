// Licenses of components that may be combined with AGPL-3.0-only code and distributed under it. A license that is not
// listed fails the check: read its terms first, then add it here.
const ALLOWED = new Set([
  "0BSD",
  "Apache-2.0",
  "Apache-2.0 WITH LLVM-exception",
  "BSD-2-Clause",
  "BSD-3-Clause",
  "BSL-1.0",
  "CC0-1.0",
  "CDLA-Permissive-2.0",
  "ISC",
  "MIT",
  "MIT-0",
  "MPL-2.0", // section 3.3 allows distribution under the AGPL; the source stays available at the listed address
  "OFL-1.1", // fonts: bundled next to the program, not combined with it
  "Unicode-3.0",
  "Unlicense",
  "WTFPL",
  "Zlib",
  "blessing", // SQLite, public domain
]);

/** Evaluates an SPDX expression: every AND part and at least one OR part must be allowed. Returns a problem or null. */
export function licenseProblem(expression) {
  if (!expression) return "no license is stated";
  const tokens = expression.match(/\(|\)|[^\s()]+/g) ?? [];
  let i = 0;
  // OR binds weaker than AND, WITH belongs to the license before it.
  const either = () => {
    let good = both();
    while (tokens[i] === "OR") {
      i++;
      const next = both();
      good ||= next;
    }
    return good;
  };
  const both = () => {
    let good = one();
    while (tokens[i] === "AND") {
      i++;
      const next = one();
      good &&= next;
    }
    return good;
  };
  const one = () => {
    if (tokens[i] === "(") {
      i++;
      const good = either();
      if (tokens[i++] !== ")") throw new SyntaxError();
      return good;
    }
    let id = tokens[i++];
    if (!id || /^(AND|OR|WITH|\))$/.test(id)) throw new SyntaxError();
    if (tokens[i] === "WITH") {
      id += ` WITH ${tokens[i + 1]}`;
      i += 2;
    }
    return ALLOWED.has(id);
  };
  try {
    const good = either();
    if (i !== tokens.length) throw new SyntaxError();
    return good ? null : `the license "${expression}" is not on the list of compatible ones`;
  } catch {
    return `the license "${expression}" cannot be read`;
  }
}
