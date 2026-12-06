# Build Glyph from source

Use Rust 1.96 and the committed Cargo lockfile. Windows needs the MSVC C++ build tools and a Windows SDK with `fxc.exe`. Set `GPUI_FXC_PATH` to the compiler path if Cargo cannot discover it. On Ubuntu, install the Fontconfig, FreeType, X11/XCB, xkbcommon, Wayland, Vulkan, and ALSA development packages listed in CI. [Platform build setup](../../.github/workflows/checks.yml)

~~~sh
cargo run --locked --release -p glyph
~~~

On Windows, add `--features packaged-library --bins` to a release build to produce the separate lightweight launcher.

The offline browser package requires Python 3 and the Rust WebAssembly target.

~~~sh
rustup target add wasm32-wasip1
python web/build.py dist/Glyph.html
~~~

Open the generated HTML in a supported browser. The release builder remaps paths before compiling and uses isolated targets for verification. [Packaging workflow](../../.github/workflows/candidates.yml) · [Architecture](architecture.md)
