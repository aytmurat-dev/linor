import { expect, test } from "vitest";
import api from "./api.ts?raw";

// The backend and api.ts are written by hand on both sides; a renamed parameter or field would
// only show in the running application (H07-06).
const files = import.meta.glob<string>("../src-tauri/src/*.rs", { query: "?raw", import: "default", eager: true });
const sources = Object.entries(files).filter(([path]) => !path.endsWith("_tests.rs"));
const code = (text: string) => text.replace(/\/\/.*|\/\*[\s\S]*?\*\//g, "");
const camel = (name: string) => name.replace(/_(\w)/g, (_, c: string) => c.toUpperCase());

/** Splits at the commas that are not inside of brackets. */
function parts(text: string): string[] {
  const list = [""];
  let depth = 0;
  for (const c of text.replace(/[-=]>/g, "")) {
    if ("([{<".includes(c)) depth++;
    if (")]}>".includes(c)) depth--;
    if (c === "," && depth === 0) list.push("");
    else list[list.length - 1] += c;
  }
  return list.map((part) => part.trim()).filter((part) => part !== "");
}

/** The text between the bracket at `from` and its partner. */
function inside(text: string, from: number): string {
  let depth = 0;
  for (let i = from; i < text.length; i++) {
    if ("([{".includes(text[i]!)) depth++;
    if (")]}".includes(text[i]!) && --depth === 0) return text.slice(from + 1, i);
  }
  throw new Error("no closing bracket");
}

const commands = new Map<string, string[]>();
const rust = code(files["../src-tauri/src/commands.rs"]!);
for (const found of rust.matchAll(/#\[tauri::command[^\]]*\]\s*pub (?:async )?fn (\w+)\(/g)) {
  const params = parts(inside(rust, found.index + found[0].length - 1)).map((param) => param.split(/:(.*)/s));
  // Tauri fills these in.
  const own = params.filter(([, type]) => !/^\s*(AppState|AppHandle|WebviewWindow|Window|State|Request)\b/.test(type!));
  commands.set(found[1]!, own.map(([name]) => camel(name!.trim())).sort());
}

test("every call has the parameters of its command", () => {
  expect(commands.size).toBeGreaterThan(130);
  const text = code(api);
  const called = new Set<string>();
  for (const found of text.matchAll(/\binvoke(?:<[^()]*>)?\(/g)) {
    const [name, args] = parts(inside(text, found.index + found[0].length - 1));
    if (!name!.startsWith('"')) continue;
    const command = name!.slice(1, -1);
    called.add(command);
    // A body of raw bytes.
    if (args !== undefined && !args.startsWith("{")) continue;
    const keys = args === undefined ? [] : parts(inside(args, 0)).map((arg) => arg.split(":")[0]!.trim());
    expect([command, keys.sort()]).toEqual([command, commands.get(command)]);
  }
  // `report_*` has a name that is put together.
  const unused = [...commands.keys()].filter((name) => !called.has(name) && !name.startsWith("report_"));
  expect(unused).toEqual([]);
});

test("types with the same name have the same fields", () => {
  const structs = new Map<string, string[][]>();
  for (const [, source] of sources) {
    const text = code(source);
    for (const found of text.matchAll(/((?:#\[[^\]]*\]\s*)*)pub struct (\w+) \{/g)) {
      const [head, attributes, name] = found;
      if (!/Serialize|Deserialize/.test(attributes!)) continue;
      const fields = parts(inside(text, found.index + head.length - 1));
      const names = fields
        .filter((field) => !/serde\(([^)]*,\s*)?skip\b/.test(field))
        .map((field) => field.replace(/#\[serde\(flatten\)\][\s\S]*:\s*(\w+)$/, 'rename = "...$1"'))
        .map((field) => /rename = "([\w.]+)"/.exec(field)?.[1] ?? /(?:pub(?:\([^)]*\))? )?(\w+):[^:]/.exec(field.replace(/#\[[^\]]*\]/g, ""))![1]!);
      structs.set(name!, [...(structs.get(name!) ?? []), names.sort()]);
    }
  }
  // `#[serde(flatten)]` puts the fields of another struct here.
  const spread = (names: string[]) =>
    names.flatMap((name) => (name.startsWith("...") ? structs.get(name.slice(3))![0]! : [name])).sort();
  const text = code(api);
  const compared: string[] = [];
  for (const found of text.matchAll(/export interface (\w+) \{/g)) {
    const known = structs.get(found[1]!);
    if (known === undefined) continue;
    const body = inside(text, found.index + found[0].length - 1).replace(/;/g, ",");
    const names = parts(body).map((field) => /^(\w+)\??:/.exec(field)![1]!).sort();
    compared.push(found[1]!);
    expect.soft(known.map(spread), found[1]).toContainEqual(names);
  }
  expect(compared.length).toBeGreaterThan(30);
});

// An older build leaves its permission files behind, so only a clean copy fails to build.
test("the windows are allowed only commands that exist", () => {
  const windows = import.meta.glob<{ permissions: unknown[] }>("../src-tauri/capabilities/*.json", { import: "default", eager: true });
  const allowed = Object.values(windows).flatMap((w) => w.permissions.map(String).filter((p) => p.startsWith("allow-")));
  expect(allowed.length).toBeGreaterThan(130);
  expect(allowed.filter((p) => !commands.has(p.slice(6).replace(/-/g, "_")))).toEqual([]);
});
