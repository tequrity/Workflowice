# No Forgejo builds, on purpose

This directory exists so that Forgejo mirrors do not run the pipelines from `.github/workflows/` (Forgejo falls back to
them when it has no directory of its own). Those pipelines target GitHub Actions.
