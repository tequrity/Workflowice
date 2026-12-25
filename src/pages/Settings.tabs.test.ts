import { describe, expect, it, vi } from "vitest";
import { LOGIN_RE, pwProblem } from "../lib/password";

vi.mock("../state/app", () => ({ useApp: () => ({}) }));
const { tabsFor } = await import("./Settings");

describe("settings sections by device", () => {
  it("on Android there is no data folder, Flow, agents, own agent or autostart", () => {
    const ids = tabsFor(true, true).map((x) => x.id);
    for (const gone of ["storage", "flow", "access", "agents", "local", "system"]) expect(ids).not.toContain(gone);
    expect(ids).toContain("sync");
    expect(ids).toContain("profile");
  });
  it("on desktop, all sections", () => {
    expect(tabsFor(false, true).map((x) => x.id)).toEqual([
      "appearance",
      "language",
      "profile",
      "storage",
      "sync",
      "notes",
      "flow",
      "access",
      "agents",
      "local",
      "sounds",
      "system",
      "about",
    ]);
  });
  it("without an open profile there is no profile or sync section", () => {
    const ids = tabsFor(false, false).map((x) => x.id);
    expect(ids).not.toContain("profile");
    expect(ids).not.toContain("sync");
  });
});

describe("pwProblem — password change", () => {
  it("a short new password gets an explanation rather than the browser's English hint", () =>
    expect(pwProblem("abc", "abc")).toBe("onb.passwordShort"));
  it("the minimum is 10 characters, counted as the core counts them", () => {
    expect(pwProblem("nine char", "nine char")).toBe("onb.passwordShort");
    expect(pwProblem("😀".repeat(9), "😀".repeat(9))).toBe("onb.passwordShort");
    expect(pwProblem("ten chars!", "ten chars!")).toBeNull();
  });
  it("mismatched confirmation means the password is not changed", () =>
    expect(pwProblem("secret-pass-1", "secret-pass-2")).toBe("onb.mismatch"));
  it("all good", () => expect(pwProblem("secret-pass-1", "secret-pass-1")).toBeNull());
});

describe("LOGIN_RE — login when creating a profile", () => {
  it("accepts what the core accepts", () =>
    expect(["ivan", "a.b_c-1", "x9"].every((l) => LOGIN_RE.test(l))).toBe(true));
  it("rejects spaces, Cyrillic, uppercase and a single letter", () =>
    expect(["iv an", "іван", "Ivan", "a"].some((l) => LOGIN_RE.test(l))).toBe(false));
});
