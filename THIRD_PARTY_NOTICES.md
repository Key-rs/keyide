# Third-Party Notices

This project includes or depends on third-party open-source software. The original
copyright and license notices apply to those components.

## Vendored PSI local-query assets (PSI-2, 2026-12-19)

The following query files are derived from the `nvim-treesitter` project
(https://github.com/nvim-treesitter/nvim-treesitter), licensed under the
Apache License 2.0 (https://www.apache.org/licenses/LICENSE-2.0):

- `src/language/psi/queries/rust.locals.scm` — derived from
  `queries/rust/locals.scm`.
- `src/language/psi/queries/c.locals.scm` — derived from `queries/c/locals.scm`.
- `src/language/psi/queries/cpp.locals.scm` — derived from `queries/cpp/locals.scm`.

Copyright nvim-treesitter contributors. Local modifications: SPDX license header and
attribution comments; the C++ query is concatenated with the C query by the PSI
provider instead of using Neovim's `; inherits: c` directive; queries are executed by
keyide's own neutral PSI locals collector. Each file retains its SPDX header.

## Runtime parser and grammar dependencies

- `tree-sitter` — MIT License.
- `tree-sitter-rust`, `tree-sitter-c`, `tree-sitter-cpp` — MIT License.
- `futures` — MIT/Apache-2.0 (used for LSP request/timeout racing in the language feature router).

These are used by the product Tree-sitter PSI provider and syntax layer; their full
license texts are distributed with their crates.

## Design references (no code copied)

- IntelliJ Community PSI APIs/documentation (Apache-2.0) — referenced for
  `PsiFile`/`FileViewProvider`/`PsiReference`/`StubIndex`/`StubTree`/`LighterAST`/
  `PsiModificationTracker`/`DumbService`/`MultiHostInjector` concepts only; no JVM
  implementation was copied.
- Helix editor queries (MPL-2.0) — reviewed for comparison while selecting PSI-2/3
  query behavior; no Helix files are currently vendored.
- rust-analyzer / rowan (MIT/Apache-2.0) — architecture ideas only; not a dependency.
- GitHub stack-graphs (MIT/Apache-2.0, archived upstream) — conceptual reference only;
  not a dependency.
