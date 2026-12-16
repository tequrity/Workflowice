# Contributing to Workflowice

Bug reports, ideas, translations and pull requests are welcome. For anything larger than a small fix, please open an
issue first so we can agree on the approach. Report security problems as described in [SECURITY.md](SECURITY.md).

## Set up and build

You need Linux x86_64 (Debian 12+ or Ubuntu is easiest) and [Rust](https://rustup.rs).

```bash
git clone https://github.com/tequrity/Workflowice.git
cd Workflowice
./Workflowice.sh setup         # tools, dependencies and git hooks; no sudo
./Workflowice.sh dev           # run with hot reload on separate development data
./Workflowice.sh build linux   # .deb, .rpm and AppImage in builds/linux-x86_64/
```

All commands are described in [docs/operations.md](docs/operations.md); the code layout is in
[docs/architecture.md](docs/architecture.md).

## Demo mode

You can open the interface in a normal browser, without the Rust core: `e2e/demo.html` answers the app's commands with
made-up data. This is how the screenshots are taken, and it is the quickest way to check a visual change.

```bash
export PATH="$HOME/.local/share/Workflowice-dev/node/bin:$PATH"
WORKFLOWICE_DEV_PORT=5199 npx vite
```

Then open `http://127.0.0.1:5199/e2e/demo.html?page=stats&theme=dark&lang=en`. The most useful parameters:

| Parameter | Values |
|---|---|
| `page` | `chat`, `report`, `processes`, `planner`, `notes`, `flow`, `stats`, `settings` |
| `theme`, `style` | `light` or `dark`; a style such as `cyber`, `diesel`, `matrix`, `glass` |
| `lang`, `data` | interface language; `data=en` forces English sample data |
| `tab`, `note`, `chan` | settings section, open note, open Flow channel |
| `locked=1` | the sign-in screen |

`e2e/demo.ts` reads the rest, and `e2e/screenshots.mjs` shows them in use. When the interface starts to call a new core
command, add a fake answer to `handlers` in `e2e/demo.ts`; otherwise the browser console warns that it is missing.
`./Workflowice.sh screenshots` takes all the screenshots again.

## Test

```bash
./Workflowice.sh test
```

This runs the formatters in check mode, linters, the module structure check, type checks, and the interface, Rust, sync server and script tests. Run
`./Workflowice.sh server-test` as well if you change `server/` or `scripts/sync-server.sh` (it needs Docker).

- New or changed behavior comes with a test. For a bug fix, first add a test that fails.
- One test checks one behavior, and its name states that behavior.
- Never use real data, passwords or keys in tests and examples.

## Code style

- Write code, comments, commit messages and documentation in English. Comments explain *why*, not *what*.
- Format before committing: `npm run format` for TypeScript and `cargo fmt` in `src-tauri/` and `server/`.
- Rust must pass `clippy` without warnings; TypeScript must pass ESLint and `tsc`.
- Keep the layers separate: storage does not know about Flow, and `flow/` does not depend on Tauri. `./Workflowice.sh check-structure`, also part of `test`, fails on new module cycles. Accept a size finding in `tests/structure/` only with a reason.
- Interface text is never hard-coded: add it to every language in `src/i18n/`, or in `src-tauri/src/i18n/` for the core.
- Check visual changes in both light and dark themes, and at phone width.
- Avoid new dependencies for small things, and pin exact versions. After changing dependencies, run `./Workflowice.sh check-licenses --update`: it checks that their licenses are compatible with AGPL-3.0 and regenerates `THIRD-PARTY-NOTICES.txt`.

## Pull requests

- Keep each pull request to one topic. Use commit messages such as `feat(chat): …` or `fix(sync): …`.
- If users will notice the change, update `CHANGELOG.md` and the page's guide in `docs/guides/`. Every translated guide must have the same headings as the English one; `./Workflowice.sh check-docs` verifies this.
- `setup` enables the git hooks in `.githooks/`. Before a commit they scan the staged changes for secrets and, if the code changed, check the version and the documentation; before a push they scan the outgoing commits for secrets. Please do not bypass them.

## License

By contributing, you agree that your contribution is licensed under the project's license,
[AGPL-3.0-only](LICENSE).
