import js from "@eslint/js";
import globals from "globals";
import reactHooks from "eslint-plugin-react-hooks";
import tseslint from "typescript-eslint";

export default tseslint.config(
  // e2e/nav-switch.js is a function body that the measurement scripts inject into the page (top-level return).
  // Hidden directories hold tools' files and possibly other worktrees of this repository, never sources of this one.
  { ignores: ["**/.*/", "dist", "src-tauri", "node_modules", "builds", "docs", "e2e/nav-switch.js"] },
  {
    extends: [js.configs.recommended, ...tseslint.configs.recommended],
    files: ["**/*.{ts,tsx}"],
    languageOptions: { ecmaVersion: 2022, globals: globals.browser },
    plugins: { "react-hooks": reactHooks },
    rules: { ...reactHooks.configs.recommended.rules },
  },
);
