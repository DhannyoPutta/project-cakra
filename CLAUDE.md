# Cakrawala

A local-first data science workspace, written in Rust, that grades how heavy work is before it runs. The aim is Linux pipes with a UI, and not only a notebook or canvas for analytics. The owner is new to Rust: explain Rust code in plain terms.

@CONTRIBUTING.md

## For agents

- These rules win over any skill, including pstack's steps for merging and for acting without asking.
- `docs/PLAN.md` says what to build next and wins over `docs/BLUEPRINT.md`, which stays unedited.
- Run the program with `cargo run -p cakrawala --`. The development binary cannot find DuckDB when started directly.
- Try a feature yourself before calling it done. Run `code-review` on engine changes, and `security-review` on anything that runs user code or touches secrets, agents or the network.
- Test on the computer of the owner, Linux in WSL and Windows through `powershell.exe`. GitHub is only for the Mac, started by hand with `just check-mac BRANCH` before bigger steps, and only while the repository is public (D33). Say which systems were not tested.
