import { afterEach, describe, expect, it } from "vitest";
import { errorMessage } from ".";

describe("errorMessage — user-facing error text", () => {
  it("shows backtick commands in «quotes», not as raw markdown", () => {
    expect(errorMessage({ code: "invalid", message: "Скопіюйте з виводу `./Workflowice.sh server deploy`." })).toBe(
      "Скопіюйте з виводу «./Workflowice.sh server deploy».",
    );
  });
  it("leaves a plain string as is", () => expect(errorMessage("offline")).toBe("offline"));
});

describe("errorMessage — core text is already in the app language", () => {
  afterEach(() => {
    document.documentElement.lang = "";
  });
  it("shows the core's message as is, whatever the page language", () => {
    document.documentElement.lang = "de";
    expect(errorMessage({ code: "locked", key: "ErrLocked", params: {}, message: "Das Profil ist gesperrt" })).toBe(
      "Das Profil ist gesperrt",
    );
  });
  it("does not translate a Ukrainian message", () => {
    document.documentElement.lang = "en";
    expect(
      errorMessage({
        code: "not_found",
        key: "ErrNotFound",
        params: { what: "нотатка" },
        message: "Не знайдено: нотатка",
      }),
    ).toBe("Не знайдено: нотатка");
  });
  it("raw text without a key — as is", () => {
    expect(errorMessage({ code: "other", key: null, params: null, message: "tmux: boom" })).toBe("tmux: boom");
  });
});
