# 🦀 ngrs — Angular Compiler in Rust

Port 1:1 of `@angular/compiler` + `@angular/compiler-cli` to Rust.

## Structure

```
ngrs/
├── _submodules/angular/        # Angular source (reference)
├── crates/
│   ├── ngrs_compiler/          # @angular/compiler
│   └── ngrs_ngtsc/             # @angular/compiler-cli/ngtsc
├── bins/ngrs/                  # CLI binary
└── tests/
```

## Build

```bash
cargo build --workspace
cargo test --workspace
```

## Status

Work in progress. See plan for details.
