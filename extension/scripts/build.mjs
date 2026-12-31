// Builds the extension: `dev` (fixed identifier), `store` or `zip` (store build in one file).
import { build } from "esbuild";
import { cpSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { zip } from "./zip.mjs";

// Public key that gives the development build its identifier (EXT_ID_DEV). Nobody has the
// private half: the development build is never packed as a signed file.
const DEV_KEY =
  "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAxo/fAoy/kPC2lf+P5NJgmvtWNksJvEqBzqfbu16cmAokyukcW4NaXPS9ohlnbQvAFCrLFuMFBRquZzM5pYmuWTiq564l1Z4EInS3vihym37UxRfG9CZlqOpg//mkhzvgBqFmpzOlcZhpN8cqesdmrbiA07bpNQ+l4TFShMsgdwm/GiMyrSVOJzwRRGfAA1bKjUwNQu9t3KWxuVjELEhIj2o0Iat6bUtl72/LuV95NUmbCv2liIAkRD7AQ0A3WI72xC/jVIA5HYXEtsMNLUw7ASUysEDXBnZMPY8wR2JbEKC4TImJQuUVBsp08san1TMGVpDHaojqGXwv0e+BCFcp2QIDAQAB";

const extension = dirname(dirname(fileURLToPath(import.meta.url)));
const root = dirname(extension);
const out = join(extension, "dist");
const mode = process.argv[2];
if (!["dev", "store", "zip"].includes(mode)) throw new Error("usage: build.mjs dev|store|zip");

const version = /^version = "([^"]+)"/m.exec(readFileSync(join(root, "Cargo.toml"), "utf8"))?.[1];
if (!version) throw new Error("no version in Cargo.toml");
const readJson = (file) => JSON.parse(readFileSync(file, "utf8"));
const writeJson = (file, value) => writeFileSync(file, JSON.stringify(value, null, 2) + "\n");

rmSync(out, { recursive: true, force: true });
mkdirSync(join(out, "locales"), { recursive: true });
await build({
  entryPoints: ["sw", "blocked"].map((name) => join(extension, "src", `${name}.ts`)),
  outdir: out,
  bundle: true,
  format: "iife",
  target: "chrome116",
});
for (const file of ["blocked.html", "blocked.svg"]) cpSync(join(extension, "src", file), join(out, file));
const fonts = join(root, "packages", "ui-kit", "node_modules", "@fontsource-variable");
for (const font of ["sofia-sans", "sofia-sans-extra-condensed"]) {
  for (const script of ["latin", "cyrillic"]) {
    cpSync(join(fonts, font, "files", `${font}-${script}-wght-normal.woff2`), join(out, `${font}-${script}.woff2`));
  }
}
for (const file of readdirSync(join(root, "locales")).filter((name) => /^(?!translit-).*\.json$/.test(name))) {
  const texts = Object.entries(readJson(join(root, "locales", file)));
  const own = texts.filter(([key]) => key.startsWith("blocked."));
  writeJson(join(out, "locales", file), Object.fromEntries(own));
}
const manifest = { ...readJson(join(extension, "manifest.json")), version };
writeJson(join(out, "manifest.json"), mode === "dev" ? { ...manifest, key: DEV_KEY } : manifest);

if (mode === "zip") {
  const target = join(root, "dist", "extension");
  mkdirSync(target, { recursive: true });
  const names = readdirSync(out, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => join(entry.parentPath, entry.name).slice(out.length + 1).replaceAll("\\", "/"))
    .sort();
  const file = join(target, `linor-guard-${version}.zip`);
  writeFileSync(file, zip(names.map((name) => [name, readFileSync(join(out, name))])));
  console.log(file);
}
