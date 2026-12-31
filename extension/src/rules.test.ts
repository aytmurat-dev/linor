import { afterEach, expect, test, vi } from "vitest";
import { installRules, matchesRule, parseTarget, ruleRegex } from "./rules";

afterEach(() => vi.unstubAllGlobals());

test("pattern of a rule", () => {
  const shorts = new RegExp(ruleRegex("youtube.com/shorts"), "i");
  for (const url of [
    "https://youtube.com/shorts",
    "https://www.youtube.com/shorts/abc",
    "http://m.youtube.com/Shorts?x=1",
    "https://youtube.com./shorts#top",
    "https://youtube.com:8443/shorts/",
  ]) expect(shorts.test(url), url).toBe(true);
  for (const url of [
    "https://youtube.com/shortsabc",
    "https://youtube.com/",
    "https://notyoutube.com/shorts",
    "https://youtubexcom/shorts",
    "https://example.com/?u=https://youtube.com/shorts",
  ]) expect(shorts.test(url), url).toBe(false);

  const special = new RegExp(ruleRegex("a-b.uz/x+(1).html"), "i");
  expect(special.test("https://a-b.uz/x+(1).html")).toBe(true);
  expect(special.test("https://a-b.uz/xx(1)-html")).toBe(false);
  expect(ruleRegex("a.uz/ўйин")).toMatch(/^[ -~]+$/);
  expect(new RegExp(ruleRegex("a.uz/ўйин"), "i").test(new URL("https://a.uz/ўйин/1").href)).toBe(true);
});

test("rule and page", () => {
  const match = (rule: string, url: string) => matchesRule(rule, parseTarget(url)!);
  expect(match("youtube.com/shorts", "https://www.youtube.com/SHORTS/1?x")).toBe(true);
  expect(match("youtube.com/shorts", "https://www.youtube.com/%73horts")).toBe(true);
  expect(match("youtube.com/shorts", "https://youtube.com./shorts")).toBe(true);
  expect(match("youtube.com/shorts", "https://youtube.com/shorts2")).toBe(false);
  expect(match("youtube.com", "https://youtube.com/shorts")).toBe(false);
  expect(match("a.uz/ўйин", "https://a.uz/ўйин")).toBe(true);
  expect(match("a.uz/100%", "https://a.uz/100%/b")).toBe(true);
});

test("only web pages have a target", () => {
  for (const url of [undefined, "", "chrome://policy", "file:///C:/a", "about:blank", "https://"])
    expect(parseTarget(url)).toBeNull();
});

test("slashes count once", () => {
  for (const url of ["https://a.uz//games/1", "https://a.uz/games//new//x"]) {
    expect(matchesRule("a.uz/games", parseTarget(url)!), url).toBe(true);
    expect(new RegExp(ruleRegex("a.uz/games"), "i").test(url), url).toBe(true);
  }
  expect(new RegExp(ruleRegex("a.uz/games/new"), "i").test("https://a.uz/games//new")).toBe(true);
});

test("new rules replace the old ones; a refused pattern becomes a filter", async () => {
  const updateDynamicRules = vi.fn(async () => undefined);
  vi.stubGlobal("chrome", {
    declarativeNetRequest: {
      MAX_NUMBER_OF_REGEX_RULES: 1000,
      isRegexSupported: async ({ regex }: { regex: string }) => ({ isSupported: !regex.includes("bad") }),
      getDynamicRules: async () => [{ id: 1 }, { id: 7 }],
      updateDynamicRules,
    },
  });
  await installRules(["a.uz/x", "domain.uz", "b.uz/bad/ў"]);
  expect(updateDynamicRules).toHaveBeenCalledWith({
    removeRuleIds: [1, 7],
    addRules: [
      expect.objectContaining({
        id: 1,
        action: { type: "redirect", redirect: { extensionPath: "/blocked.html?h=a.uz&r=path%3Ax" } },
      }),
      expect.objectContaining({
        id: 2,
        condition: expect.objectContaining({ urlFilter: "||b.uz/bad/%D1%9E^" }) as unknown,
      }),
    ],
  });
});
