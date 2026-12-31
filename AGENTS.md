# Agent notes

## Build and test

- Build the Rust converter: `cargo build --manifest-path tools/f3d2cq/Cargo.toml`
- Run Rust checks: `cargo test --manifest-path tools/f3d2cq/Cargo.toml` and `cargo clippy --manifest-path tools/f3d2cq/Cargo.toml --all-targets -- -D warnings`
- On this machine, prefix Rust commands with `RUSTC_WRAPPER=` if the local `sccache-rustfs` wrapper produces empty dep-info errors.
- Python/CadQuery verification used Python 3.13 with `requirements-cadquery.txt`.

## Regeneration and validation

See `docs/f3d-to-cadquery.md` for the full workflow. The short form after installing cadmpeg and CadQuery is:

```sh
tools/f3d2cq/target/debug/f3d2cq \
  --cadmpeg /path/to/cadmpeg \
  --python .venv-cadquery/bin/python \
  all models/VH build/f3d2cq models/VH/CadQuery/generated \
  --report models/VH/CadQuery/generated/validation-report.json \
  --force
```

`build/`, `.research/`, `.venv-research/`, and Rust `target/` directories are local artifacts and must not be committed.
