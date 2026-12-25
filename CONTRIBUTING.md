# Working on Cakrawala

## Commits

- Name every commit `type(scope): what changed`, in lowercase, for example `feat(engine): load projects and report mistakes by line`. The scope is optional.
- Types: `feat`, `fix`, `test`, `docs`, `refactor`, `perf`, `build`, `ci`, `chore`.
- Commits name their human author only. AI tools are not credited in commits or pull requests.
- One change per commit.

`just setup` installs a hook that checks the name.

## Getting a change in

- The owner commits straight to `main` while working alone. Pull requests start when other people contribute.
- `just check` passes before every push. Changes to the engine are also tested on Windows, with `just check-windows`. GitHub tests nothing by itself. It is used only for the Mac, by hand before bigger steps, with `just check-mac BRANCH` (D33). Fixing a broken `main` comes before new work.
- Published history on `main` stays as it is.

Outside contributions wait until the sign-off question (O2 in [DECISIONS.md](docs/DECISIONS.md)) is settled.

## Code

- Every feature comes with a test.
- Every bug fix starts with a test that fails because of the bug.
- Code in `spikes/` is throwaway. Nothing in `crates/` imports it.
- UI work starts with a mockup that the owner has seen and agreed to. This covers changes to existing screens too.

## Decisions and experiments

- A choice that is hard to undo is agreed with the owner first, then recorded in [DECISIONS.md](docs/DECISIONS.md) with its reason.
- An experiment writes down its target before it runs. A failed result is recorded as it happened.
