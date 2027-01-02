# Releases

- Unreleased (Round 15, 2027-01-02) — Added `tools/kit-upgrade.sh` (one-command pin upgrade with `--check`), selftest coverage, identical `docs/KITS-INDEX.md`, and the README "One-command upgrade" section; newest tag stays `v0.3.0`. CI run `53263192241` green. Proof on temporary branch `r15-upgrade-proof` in glint: upgrade from `v0.2.0` to `v0.3.0` rewritten files passed Kit check run `53264067995` green; branch deleted, app main unchanged.
- v0.3.0 — Annotated tag cut at `22838581ba4e19463f3bd1fa4571ad9451287f7c` (tag object `6f6b890074d9a5a031fe03b12752896c24a99978`); includes the kit-check version guard (fails old or unknown pins), docs/UPGRADE.md and TEMPLATE.md; adopters moved to v0.3.0. CI run `53251253737` green.
- v0.2.0 — Tag pin support in kit-check, release sync guard, adopter pin table and docs.
- v0.1.0 — Initial ai-wire crate, tests and reusable kit-check workflow.
