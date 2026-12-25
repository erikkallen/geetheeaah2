# The web version

The whole game in a browser with WebGPU and current WebAssembly exceptions (tried: Chrome).

    web/build.sh                              # into web/pkg/
    python3 web/serve.py                      # then http://127.0.0.1:8080, or /?play&level=newyork
    node web/check.mjs "play&level=newyork"   # headless Chrome: errors, frames per second, a picture

Needs: `rustup target add wasm32-unknown-unknown`, WASI SDK 34 in `~/.local/opt/wasi-sdk` (or
`WASI_SDK_PATH`), and wasm-bindgen-cli 0.2.130 (`WASM_BINDGEN`; the same version as in `Cargo.toml`).

- Data files go through `src/files.rs`; `build.rs` puts them in the program. Bevy fetches textures and sounds.
- Luau is C++, built with the WASI SDK (`build.sh`). It shares Rust's allocator (`src/web.rs`), and its
  few system calls are in `wasi.js`.
- Its C++ constructors must run exactly once, before Luau starts: `App::new()` does that.

Not there yet: saves and settings are not kept, and the editor can't write maps. Sound is untested.
