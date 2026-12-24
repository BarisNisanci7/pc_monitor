// Writes THIRD-PARTY-NOTICES.txt: the licences of everything that ends up in the installer.
// Run `pnpm bridge` and `pnpm notices` after the packages change.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const root = join(import.meta.dirname, "..");
const json = (path) => JSON.parse(readFileSync(path, "utf8"));
const read = (path) => readFileSync(path, "utf8").replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n").replace(/[ \t]+$/gm, "").trim();

/** The licence files of a package. With a choice that includes MIT, only the MIT text. */
function texts(dir, license) {
  const files = readdirSync(dir, { withFileTypes: true })
    .filter((f) => f.isFile() && /^(licen[cs]e|copying|unlicense|notice|copyright)/i.test(f.name) && !/\.(rs|json|toml|spdx|html)$/i.test(f.name))
    .map((f) => f.name);
  const mit = /\bOR\b|\//.test(license) && /\bMIT\b/.test(license) ? files.filter((f) => /mit/i.test(f)) : [];
  return (mit.length ? mit : files).map((f) => read(join(dir, f))).filter(Boolean);
}

function rust() {
  const cwd = join(root, "src-tauri");
  const run = (...args) => execFileSync("cargo", args, { cwd, encoding: "utf8", maxBuffer: 1 << 28 });
  const target = "x86_64-pc-windows-msvc";
  // Without what only runs during the build.
  const used = new Set(run("tree", "--locked", "-e", "normal,no-proc-macro", "--target", target, "--prefix", "none", "--no-dedupe").split("\n").map((l) => l.split(" ").slice(0, 2).join(" ")));
  const all = JSON.parse(run("metadata", "--locked", "--format-version", "1", "--filter-platform", target)).packages;
  return all
    .filter((p) => p.source && used.has(`${p.name} v${p.version}`))
    .map((p) => ({ name: p.name, version: p.version, license: p.license ?? "see below", url: p.repository ?? p.homepage, authors: p.authors, texts: texts(join(p.manifest_path, ".."), p.license ?? "") }));
}

function web() {
  const found = new Map();
  const add = (name, from) => {
    let dir = from;
    while (!existsSync(join(dir, "node_modules", name, "package.json"))) {
      if (join(dir, "..") === dir) throw new Error(`${name} is not installed`);
      dir = join(dir, "..");
    }
    dir = join(dir, "node_modules", name);
    const p = json(join(dir, "package.json"));
    if (found.has(name)) return;
    found.set(name, { name, version: p.version, license: p.license, url: p.homepage ?? p.repository?.url ?? `https://www.npmjs.com/package/${name}`, authors: [p.author?.name ?? p.author].filter(Boolean), texts: texts(dir, p.license) });
    for (const d of Object.keys(p.dependencies ?? {})) add(d, realpath(dir));
  };
  const realpath = (dir) => execFileSync(process.execPath, ["-p", `require("fs").realpathSync(${JSON.stringify(dir)})`], { encoding: "utf8" }).trim();
  // Tailwind's base styles are part of the built CSS.
  for (const d of [...Object.keys(json(join(root, "package.json")).dependencies), "tailwindcss"]) add(d, root);
  return [...found.values()];
}

function dotnet() {
  const packages = join(process.env.NUGET_PACKAGES ?? join(homedir(), ".nuget", "packages"));
  const assets = json(join(root, "bridge", "obj", "project.assets.json"));
  const shipped = new Set(readdirSync(join(root, "src-tauri", "resources", "bridge")));
  const used = Object.values(assets.targets).flatMap((t) => Object.entries(t).filter(([, v]) => Object.keys({ ...v.runtime, ...v.runtimeTargets, ...v.native }).some((f) => shipped.has(f.split("/").pop()))).map(([k]) => k));
  return [...new Set(used)].map((id) => {
    const dir = join(packages, assets.libraries[id].path);
    const spec = read(join(dir, readdirSync(dir).find((f) => f.endsWith(".nuspec"))));
    const tag = (t) => spec.match(new RegExp(`<${t}(?: [^>]*)?>([^<]*)</${t}>`))?.[1];
    const [name, version] = id.split("/");
    const expression = spec.match(/<license type="expression">([^<]*)/)?.[1];
    const url = spec.match(/<repository [^>]*url="([^"]*)/)?.[1] ?? tag("projectUrl");
    return { name, version, license: expression ?? "see below", url, authors: [tag("copyright") ?? tag("authors")].filter(Boolean), texts: texts(dir, expression ?? "") };
  });
}

/** For packages that only name their licence; the copyright holder stands in the list. */
const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.`;

const groups = [["App (Rust)", rust()], ["Interface", web()], ["Sensor helper (.NET)", dotnet()]];
const every = groups.flatMap(([, list]) => list);
for (const p of every.filter((p) => !p.texts.length)) {
  p.bare = true;
  const like = every.find((q) => !q.bare && q.texts.length && (q.url === p.url || (p.license === "MPL-2.0" && q.license === "MPL-2.0")));
  if (like) p.texts = like.texts;
  else if (/\bMIT\b/.test(p.license)) p.texts = [MIT];
  else throw new Error(`no licence text for ${p.name} (${p.license})`);
}
const byText = new Map();
const label = (p) => `${p.name} ${p.version}`;
for (const [, list] of groups) for (const p of list) for (const t of p.texts) byText.set(t, [...(byText.get(t) ?? []), label(p)]);

const line = "=".repeat(80);
const out = [
  "PC Monitor contains the software listed here. Each part stays under its own licence;",
  "PC Monitor itself is under the GNU General Public License v3.0 (see LICENSE).",
  "The source code of every part is at the address next to it.",
];
for (const [title, list] of groups) {
  out.push("", line, title, line, "");
  for (const p of list.sort((a, b) => a.name.localeCompare(b.name, "en"))) out.push(`${label(p)} | ${p.license} | ${(p.url ?? "").replace(/^git\+/, "")}${p.bare && p.authors.length ? ` | ${p.authors.join(", ")}` : ""}`);
}
out.push("", "IntelMCHBAR.bin (PawnIO module) 0.2.12 | LGPL-2.1-or-later | https://github.com/namazso/PawnIO.Modules");
byText.set(read(join(root, "bridge", "PawnIo", "COPYING")), ["IntelMCHBAR.bin (PawnIO module) 0.2.12"]);
for (const [text, names] of byText) out.push("", line, ...names.sort(), line, "", text);
writeFileSync(join(root, "THIRD-PARTY-NOTICES.txt"), out.join("\n") + "\n");

console.log(groups.map(([title, list]) => `${title}: ${list.length}`).join(", "));
