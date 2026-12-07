# Sanggar

Local-first generative studio: a Rust core that drives `stable-diffusion.cpp` as a sidecar.
Feature behaviour is modelled on WanGP (`../WanGP`, read-only reference).

## Rules (the hooks enforce the first four)

1. **Test first.** Write the failing test, commit it as `test(red): ...`, then make it pass.
2. **Complexity note on every function**, private ones included:
   `/// # Complexity` followed by `O(...)` and what `n` is.
3. **No `unsafe`, `unwrap`, `expect`, `panic!`, `todo!` or `[]` indexing** outside tests. Return errors.
4. **Conventional commits**, subject up to 72 characters.
5. The hook only checks that a note exists. Whether the O(...) is true is checked in review:
   state the cost of the library calls too (a `BTreeMap` lookup is O(log n), not O(1)).
6. Pick the data structure for the cost first. Anything O(n^2) or worse needs a reason in the doc comment.
7. Never use `--no-verify`. If a rule is wrong, change the rule in its own commit.
8. Domain logic (`crates/core`) does no I/O, so it can be tested without a GPU or a model.
9. Models, media and secrets never go into git.

## Commands

- `scripts/check.sh` runs every gate.
- `git config core.hooksPath .githooks` is needed once per clone.
