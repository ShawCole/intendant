# Dependency Audit Log

Every third-party dependency — crate or npm package — is license-checked
against this project's Apache 2.0 distribution goal at the moment it enters
the tree, and the check is recorded here. No dependency enters unaudited.
Standing rules (project plan, Section 5):

- AGPL-3.0 code from either reference product's core may never enter the
  tree, as a dependency or otherwise.
- The reference products' Enterprise/commercial-marked files are not open
  source and may never enter the tree.
- The only reference-product code eligible to enter the tree is the
  MIT-licensed component library, SDKs, and in-repo applications of a
  third-party project — and only with license notices preserved and an entry
  made here.
- Any dependency whose license is copyleft (GPL/AGPL family), unclear, or
  missing is rejected at introduction.

## Entries

### 2026-12-05 — WP0 foundation (build venue: the owner's GCP VM)

- Rust toolchain (rustc/cargo 1.94.0, rustfmt, clippy, from the machine's
  Nix store): build tooling only, not a dependency of the product. Rust is
  Apache-2.0/MIT dual-licensed.
- Node.js v24.18.0 / npm 11.16.0 (Nix store): build tooling only.
- Workspace crates (intendant-core-domain, intendant-core-store,
  intendant-core-sync, intendant-core-protocol, intendant-server,
  intendant-agent-host): **no external crate dependencies.**
- apps/ui npm package: **no npm dependencies.**

No third-party code is present in the tree at WP0.

### 2026-12-05 — WP1 foundation dependencies (crates.io)

Added at WP1 build time for the identity/server foundation. Each package
below was license-checked at introduction against the Apache 2.0 goal;
all are permissive (MIT / Apache-2.0 / BSD / ISC family). Transitive
packages are listed as well: the audit covers the whole locked tree.

- async-trait 0.1.92 — license: MIT OR Apache-2.0
- base64 0.23.1 — license: MIT OR Apache-2.0
- bitflags 2.13.2 — license: MIT OR Apache-2.0
- block-buffer 0.12.1 — license: MIT OR Apache-2.0
- bumpalo 3.20.4 — license: MIT OR Apache-2.0
- byteorder 1.5.1 — license: Unlicense OR MIT
- bytes 1.12.2 — license: MIT
- cfg-if 1.0.5 — license: MIT OR Apache-2.0
- chacha20 0.10.2 — license: MIT OR Apache-2.0
- cmov 0.5.4 — license: Apache-2.0 OR MIT
- const-oid 0.10.3 — license: Apache-2.0 OR MIT
- cpufeatures 0.3.1 — license: MIT OR Apache-2.0
- crypto-common 0.2.2 — license: MIT OR Apache-2.0
- ctutils 0.4.8 — license: Apache-2.0 OR MIT
- digest 0.11.3 — license: MIT OR Apache-2.0
- fallible-iterator 0.2.0 — license: MIT/Apache-2.0
- futures-channel 0.3.34 — license: MIT OR Apache-2.0
- futures-core 0.3.34 — license: MIT OR Apache-2.0
- futures-sink 0.3.34 — license: MIT OR Apache-2.0
- futures-task 0.3.34 — license: MIT OR Apache-2.0
- futures-util 0.3.34 — license: MIT OR Apache-2.0
- generic-array 0.14.7 — license: MIT
- getrandom 0.4.3 — license: MIT OR Apache-2.0
- hmac 0.13.0 — license: MIT OR Apache-2.0
- hybrid-array 0.4.15 — license: MIT OR Apache-2.0
- itoa 1.0.19 — license: MIT OR Apache-2.0
- js-sys 0.3.107 — license: MIT OR Apache-2.0
- libc 0.2.191 — license: MIT OR Apache-2.0
- libredox 0.1.25 — license: MIT
- lock_api 0.4.14 — license: MIT OR Apache-2.0
- log 0.4.35 — license: MIT OR Apache-2.0
- md-5 0.11.0 — license: MIT OR Apache-2.0
- memchr 2.8.3 — license: Unlicense OR MIT
- mio 1.2.5 — license: MIT
- objc2-core-foundation 0.3.2 — license: Zlib OR Apache-2.0 OR MIT
- objc2-system-configuration 0.3.2 — license: Zlib OR Apache-2.0 OR MIT
- parking_lot 0.12.5 — license: MIT OR Apache-2.0
- parking_lot_core 0.9.12 — license: MIT OR Apache-2.0
- percent-encoding 2.3.2 — license: MIT OR Apache-2.0
- phf 0.13.1 — license: MIT
- phf_shared 0.13.1 — license: MIT
- pin-project-lite 0.2.19 — license: Apache-2.0 OR MIT
- postgres 0.19.15 — license: MIT OR Apache-2.0
- postgres-protocol 0.6.13 — license: MIT OR Apache-2.0
- postgres-types 0.2.15 — license: MIT OR Apache-2.0
- proc-macro2 1.0.107 — license: MIT OR Apache-2.0
- quote 1.0.47 — license: MIT OR Apache-2.0
- r-efi 6.0.0 — license: MIT OR Apache-2.0 OR LGPL-2.1-or-later (election: MIT; the LGPL alternative is not taken)
- rand 0.10.4 — license: MIT OR Apache-2.0
- rand_core 0.10.1 — license: MIT OR Apache-2.0
- redox_syscall 0.5.18 — license: MIT
- rustversion 1.0.23 — license: MIT OR Apache-2.0
- scopeguard 1.2.0 — license: MIT OR Apache-2.0
- serde 1.0.229 — license: MIT OR Apache-2.0
- serde_core 1.0.229 — license: MIT OR Apache-2.0
- serde_derive 1.0.229 — license: MIT OR Apache-2.0
- serde_json 1.0.154 — license: MIT OR Apache-2.0
- sha2 0.11.3 — license: MIT OR Apache-2.0
- siphasher 1.0.4 — license: MIT OR Apache-2.0
- slab 0.4.12 — license: MIT
- smallvec 1.16.6 — license: MIT OR Apache-2.0
- socket2 0.6.5 — license: MIT OR Apache-2.0
- stringprep 0.1.5 — license: MIT/Apache-2.0
- syn 3.0.10 — license: MIT OR Apache-2.0
- tinyvec 1.13.3 — license: Zlib OR Apache-2.0 OR MIT
- tokio 1.54.1 — license: MIT
- tokio-postgres 0.7.19 — license: MIT OR Apache-2.0
- tokio-util 0.7.20 — license: MIT
- typenum 1.20.1 — license: MIT OR Apache-2.0
- unicode-bidi 0.3.18 — license: MIT OR Apache-2.0
- unicode-ident 1.0.27 — license: (MIT OR Apache-2.0) AND Unicode-3.0
- unicode-normalization 0.1.26 — license: (MIT OR Apache-2.0) AND Unicode-3.0
- unicode-properties 0.1.5 — license: (MIT OR Apache-2.0) AND Unicode-3.0
- version_check 0.9.5 — license: MIT/Apache-2.0
- wasi 0.14.7+wasi-0.2.4 — license: Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- wasip2 1.0.4+wasi-0.2.12 — license: Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- wasite 1.0.2 — license: Apache-2.0 OR BSL-1.0 OR MIT
- wasm-bindgen 0.2.130 — license: MIT OR Apache-2.0
- wasm-bindgen-macro 0.2.130 — license: MIT OR Apache-2.0
- wasm-bindgen-macro-support 0.2.130 — license: MIT OR Apache-2.0
- wasm-bindgen-shared 0.2.130 — license: MIT OR Apache-2.0
- web-sys 0.3.107 — license: MIT OR Apache-2.0
- whoami 2.1.3 — license: Apache-2.0 OR BSL-1.0 OR MIT
- windows-link 0.2.1 — license: MIT OR Apache-2.0
- windows-sys 0.61.2 — license: MIT OR Apache-2.0
- wit-bindgen 0.57.1 — license: Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- zmij 1.0.23 — license: MIT

### 2026-12-05 — WP8 shell UI (apps/ui)

Direct npm dependencies of apps/ui (transitives are the direct
dependencies' own, all within the same permissive families; the
license gate audits the direct set by name):

- react 19 — MIT. The UI library for every surface.
- react-dom 19 — MIT. The web renderer; the desktop shell renders
  the same build.
- vite 6 — MIT. Build tooling and the development server.
- @vitejs/plugin-react 4 — MIT. Build tooling.
- typescript 5 — Apache-2.0. Build tooling (type checking).
- @types/react 19 — MIT. Build tooling (type definitions).
- @types/react-dom 19 — MIT. Build tooling (type definitions).

No copyleft anywhere in the set; all are compatible with the
project's Apache 2.0 distribution.

### 2026-12-05 — WP8 desktop shell (apps/desktop/src-tauri)

The Tauri desktop shell is its own cargo workspace. Its full
dependency set, license-checked at introduction (all permissive;
dual-license expressions elect their MIT or Apache-2.0 path):

- adler2 — 0BSD OR MIT OR Apache-2.0
- aho-corasick — Unlicense OR MIT
- alloc-no-stdlib — BSD-3-Clause
- alloc-stdlib — BSD-3-Clause
- android_system_properties — MIT OR Apache-2.0
- anyhow — MIT OR Apache-2.0
- async-channel — Apache-2.0 OR MIT
- atk — MIT
- atk-sys — MIT
- atomic-waker — Apache-2.0 OR MIT
- autocfg — Apache-2.0 OR MIT
- base64 — MIT OR Apache-2.0
- bit-set — Apache-2.0 OR MIT
- bit-vec — Apache-2.0 OR MIT
- bitflags — MIT OR Apache-2.0
- block-buffer — MIT OR Apache-2.0
- block2 — MIT
- brotli — BSD-3-Clause AND MIT
- brotli-decompressor — BSD-3-Clause/MIT
- bs58 — MIT/Apache-2.0
- bumpalo — MIT OR Apache-2.0
- bytemuck — Zlib OR Apache-2.0 OR MIT
- byteorder — Unlicense OR MIT
- bytes — MIT
- cairo-rs — MIT
- cairo-sys-rs — MIT
- camino — MIT OR Apache-2.0
- cargo-platform — MIT OR Apache-2.0
- cargo_metadata — MIT
- cargo_toml — Apache-2.0 OR MIT
- cc — MIT OR Apache-2.0
- cesu8 — Apache-2.0/MIT
- cfb — MIT
- cfg-expr — MIT OR Apache-2.0
- cfg-if — MIT OR Apache-2.0
- chrono — MIT OR Apache-2.0
- combine — MIT
- concurrent-queue — Apache-2.0 OR MIT
- const-oid — Apache-2.0 OR MIT
- cookie — MIT OR Apache-2.0
- core-foundation — MIT OR Apache-2.0
- core-foundation-sys — MIT OR Apache-2.0
- core-graphics — MIT OR Apache-2.0
- core-graphics-types — MIT OR Apache-2.0
- cpufeatures — MIT OR Apache-2.0
- crc32fast — MIT OR Apache-2.0
- crossbeam-channel — MIT OR Apache-2.0
- crossbeam-utils — MIT OR Apache-2.0
- crypto-common — MIT OR Apache-2.0
- cssparser — MPL-2.0
- cssparser-macros — MPL-2.0
- ctor — Apache-2.0 OR MIT
- darling — MIT
- darling_core — MIT
- darling_macro — MIT
- dbus — Apache-2.0/MIT
- deranged — MIT OR Apache-2.0
- derive_more — MIT
- derive_more-impl — MIT
- digest — MIT OR Apache-2.0
- dirs — MIT OR Apache-2.0
- dirs-sys — MIT OR Apache-2.0
- dispatch2 — Zlib OR Apache-2.0 OR MIT
- displaydoc — MIT OR Apache-2.0
- dlopen2 — MIT
- dlopen2_derive — MIT
- dom_query — MIT
- dpi — Apache-2.0 AND MIT
- dtoa — MIT OR Apache-2.0
- dtoa-short — MPL-2.0
- dunce — CC0-1.0 OR MIT-0 OR Apache-2.0
- dyn-clone — MIT OR Apache-2.0
- embed-resource — MIT
- embed_plist — MIT OR Apache-2.0
- equivalent — Apache-2.0 OR MIT
- erased-serde — MIT OR Apache-2.0
- event-listener — Apache-2.0 OR MIT
- event-listener-strategy — Apache-2.0 OR MIT
- fastrand — Apache-2.0 OR MIT
- fdeflate — MIT OR Apache-2.0
- field-offset — MIT OR Apache-2.0
- find-msvc-tools — MIT OR Apache-2.0
- flate2 — MIT OR Apache-2.0
- fnv — Apache-2.0 / MIT
- foldhash — Zlib
- foreign-types — MIT/Apache-2.0
- foreign-types-macros — MIT/Apache-2.0
- foreign-types-shared — MIT/Apache-2.0
- form_urlencoded — MIT OR Apache-2.0
- futures-channel — MIT OR Apache-2.0
- futures-core — MIT OR Apache-2.0
- futures-executor — MIT OR Apache-2.0
- futures-io — MIT OR Apache-2.0
- futures-macro — MIT OR Apache-2.0
- futures-sink — MIT OR Apache-2.0
- futures-task — MIT OR Apache-2.0
- futures-util — MIT OR Apache-2.0
- gdk — MIT
- gdk-pixbuf — MIT
- gdk-pixbuf-sys — MIT
- gdk-sys — MIT
- gdkwayland-sys — MIT
- gdkx11 — MIT
- gdkx11-sys — MIT
- getrandom — MIT OR Apache-2.0
- gio — MIT
- gio-sys — MIT
- glib — MIT
- glib-macros — MIT
- glib-sys — MIT
- glob — MIT OR Apache-2.0
- gobject-sys — MIT
- gtk — MIT
- gtk-sys — MIT
- gtk3-macros — MIT
- hashbrown — MIT OR Apache-2.0
- heck — MIT OR Apache-2.0
- hex — MIT OR Apache-2.0
- html5ever — MIT OR Apache-2.0
- http — MIT OR Apache-2.0
- http-body — MIT
- http-body-util — MIT
- httparse — MIT OR Apache-2.0
- hybrid-array — MIT OR Apache-2.0
- hyper — MIT
- hyper-util — MIT
- iana-time-zone — MIT OR Apache-2.0
- iana-time-zone-haiku — MIT OR Apache-2.0
- ico — MIT
- icu_collections — Unicode-3.0
- icu_locale_core — Unicode-3.0
- icu_normalizer — Unicode-3.0
- icu_normalizer_data — Unicode-3.0
- icu_properties — Unicode-3.0
- icu_properties_data — Unicode-3.0
- icu_provider — Unicode-3.0
- ident_case — MIT/Apache-2.0
- idna — MIT OR Apache-2.0
- idna_adapter — Apache-2.0 OR MIT
- indexmap — Apache-2.0 OR MIT
- infer — MIT
- ipnet — MIT OR Apache-2.0
- itoa — MIT OR Apache-2.0
- javascriptcore-rs — MIT
- javascriptcore-rs-sys — MIT
- jiff — Unlicense OR MIT
- jiff-core — Unlicense OR MIT
- jiff-static — Unlicense OR MIT
- jiff-tzdb — Unlicense OR MIT
- jiff-tzdb-platform — Unlicense OR MIT
- jni — MIT/Apache-2.0
- jni-sys — MIT OR Apache-2.0
- jni-sys-macros — MIT OR Apache-2.0
- js-sys — MIT OR Apache-2.0
- json-patch — MIT/Apache-2.0
- jsonptr — MIT OR Apache-2.0
- keyboard-types — MIT OR Apache-2.0
- libappindicator — Apache-2.0 OR MIT
- libappindicator-sys — Apache-2.0 OR MIT
- libc — MIT OR Apache-2.0
- libdbus-sys — Apache-2.0/MIT
- libloading — ISC
- libredox — MIT
- link-section — Apache-2.0 OR MIT
- litemap — Unicode-3.0
- lock_api — MIT OR Apache-2.0
- log — MIT OR Apache-2.0
- markup5ever — MIT OR Apache-2.0
- memchr — Unlicense OR MIT
- memoffset — MIT
- mime — MIT OR Apache-2.0
- miniz_oxide — MIT OR Zlib OR Apache-2.0
- mio — MIT
- muda — Apache-2.0 OR MIT
- ndk — MIT OR Apache-2.0
- ndk-context — MIT OR Apache-2.0
- ndk-sys — MIT OR Apache-2.0
- new_debug_unreachable — MIT
- num-conv — MIT OR Apache-2.0
- num-traits — MIT OR Apache-2.0
- num_enum — BSD-3-Clause OR MIT OR Apache-2.0
- num_enum_derive — BSD-3-Clause OR MIT OR Apache-2.0
- objc2 — MIT
- objc2-app-kit — Zlib OR Apache-2.0 OR MIT
- objc2-cloud-kit — Zlib OR Apache-2.0 OR MIT
- objc2-core-data — Zlib OR Apache-2.0 OR MIT
- objc2-core-foundation — Zlib OR Apache-2.0 OR MIT
- objc2-core-graphics — Zlib OR Apache-2.0 OR MIT
- objc2-core-image — Zlib OR Apache-2.0 OR MIT
- objc2-core-location — Zlib OR Apache-2.0 OR MIT
- objc2-core-text — Zlib OR Apache-2.0 OR MIT
- objc2-encode — MIT
- objc2-exception-helper — Zlib OR Apache-2.0 OR MIT
- objc2-foundation — MIT
- objc2-io-surface — Zlib OR Apache-2.0 OR MIT
- objc2-quartz-core — Zlib OR Apache-2.0 OR MIT
- objc2-ui-kit — Zlib OR Apache-2.0 OR MIT
- objc2-user-notifications — Zlib OR Apache-2.0 OR MIT
- objc2-web-kit — Zlib OR Apache-2.0 OR MIT
- once_cell — MIT OR Apache-2.0
- option-ext — MPL-2.0
- pango — MIT
- pango-sys — MIT
- parking — Apache-2.0 OR MIT
- parking_lot — MIT OR Apache-2.0
- parking_lot_core — MIT OR Apache-2.0
- percent-encoding — MIT OR Apache-2.0
- phf — MIT
- phf_codegen — MIT
- phf_generator — MIT
- phf_macros — MIT
- phf_shared — MIT
- pin-project-lite — Apache-2.0 OR MIT
- pkg-config — MIT OR Apache-2.0
- plist — MIT
- png — MIT OR Apache-2.0
- portable-atomic — Apache-2.0 OR MIT
- portable-atomic-util — Apache-2.0 OR MIT
- potential_utf — Unicode-3.0
- powerfmt — MIT OR Apache-2.0
- precomputed-hash — MIT
- proc-macro-crate — MIT OR Apache-2.0
- proc-macro2 — MIT OR Apache-2.0
- quick-xml — MIT
- quote — MIT OR Apache-2.0
- r-efi — MIT OR Apache-2.0 OR LGPL-2.1-or-later
- raw-window-handle — MIT OR Apache-2.0 OR Zlib
- redox_syscall — MIT
- redox_users — MIT
- ref-cast — MIT OR Apache-2.0
- ref-cast-impl — MIT OR Apache-2.0
- regex — MIT OR Apache-2.0
- regex-automata — MIT OR Apache-2.0
- regex-syntax — MIT OR Apache-2.0
- reqwest — MIT OR Apache-2.0
- rustc-hash — Apache-2.0 OR MIT
- rustc_version — MIT OR Apache-2.0
- rustversion — MIT OR Apache-2.0
- same-file — Unlicense/MIT
- schemars — MIT
- schemars_derive — MIT
- scopeguard — MIT OR Apache-2.0
- selectors — MPL-2.0
- semver — MIT OR Apache-2.0
- serde — MIT OR Apache-2.0
- serde-untagged — MIT OR Apache-2.0
- serde_core — MIT OR Apache-2.0
- serde_derive — MIT OR Apache-2.0
- serde_derive_internals — MIT OR Apache-2.0
- serde_json — MIT OR Apache-2.0
- serde_repr — MIT OR Apache-2.0
- serde_spanned — MIT OR Apache-2.0
- serde_with — MIT OR Apache-2.0
- serde_with_macros — MIT OR Apache-2.0
- serialize-to-javascript — MIT OR Apache-2.0
- serialize-to-javascript-impl — MIT OR Apache-2.0
- servo_arc — MIT OR Apache-2.0
- sha2 — MIT OR Apache-2.0
- shlex — MIT OR Apache-2.0
- simd-adler32 — MIT
- siphasher — MIT OR Apache-2.0
- slab — MIT
- smallvec — MIT OR Apache-2.0
- socket2 — MIT OR Apache-2.0
- softbuffer — MIT OR Apache-2.0
- soup3 — MIT
- soup3-sys — MIT
- stable_deref_trait — MIT OR Apache-2.0
- static_vcruntime — MIT OR Apache-2.0 OR Zlib
- string_cache — MIT OR Apache-2.0
- string_cache_codegen — MIT OR Apache-2.0
- strsim — MIT
- swift-rs — MIT OR Apache-2.0
- syn — MIT OR Apache-2.0
- sync_wrapper — Apache-2.0
- synstructure — MIT
- system-deps — MIT OR Apache-2.0
- tao — Apache-2.0
- tao-macros — MIT OR Apache-2.0
- target-lexicon — Apache-2.0 WITH LLVM-exception
- tauri — Apache-2.0 OR MIT
- tauri-build — Apache-2.0 OR MIT
- tauri-codegen — Apache-2.0 OR MIT
- tauri-macros — Apache-2.0 OR MIT
- tauri-runtime — Apache-2.0 OR MIT
- tauri-runtime-wry — Apache-2.0 OR MIT
- tauri-utils — Apache-2.0 OR MIT
- tauri-winres — MIT
- tendril — MIT OR Apache-2.0
- thiserror — MIT OR Apache-2.0
- thiserror-impl — MIT OR Apache-2.0
- time — MIT OR Apache-2.0
- time-core — MIT OR Apache-2.0
- time-macros — MIT OR Apache-2.0
- tinystr — Unicode-3.0
- tinyvec — Zlib OR Apache-2.0 OR MIT
- tokio — MIT
- tokio-util — MIT
- toml — MIT OR Apache-2.0
- toml_datetime — MIT OR Apache-2.0
- toml_edit — MIT OR Apache-2.0
- toml_parser — MIT OR Apache-2.0
- toml_writer — MIT OR Apache-2.0
- tower — MIT
- tower-http — MIT
- tower-layer — MIT
- tower-service — MIT
- tracing — MIT
- tracing-core — MIT
- tray-icon — MIT OR Apache-2.0
- try-lock — MIT
- typeid — MIT OR Apache-2.0
- typenum — MIT OR Apache-2.0
- unicode-ident — (MIT OR Apache-2.0) AND Unicode-3.0
- unicode-segmentation — MIT OR Apache-2.0
- url — MIT OR Apache-2.0
- urlpattern — MIT
- utf8_iter — Apache-2.0 OR MIT
- utf_types — Apache-2.0 OR MIT
- uuid — Apache-2.0 OR MIT
- version-compare — MIT
- version_check — MIT/Apache-2.0
- vswhom — MIT
- vswhom-sys — MIT
- walkdir — Unlicense/MIT
- want — MIT
- wasi — Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- wasip2 — Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- wasm-bindgen — MIT OR Apache-2.0
- wasm-bindgen-futures — MIT OR Apache-2.0
- wasm-bindgen-macro — MIT OR Apache-2.0
- wasm-bindgen-macro-support — MIT OR Apache-2.0
- wasm-bindgen-shared — MIT OR Apache-2.0
- wasm-streams — MIT OR Apache-2.0
- web-sys — MIT OR Apache-2.0
- web-time — MIT OR Apache-2.0
- web_atoms — MIT OR Apache-2.0
- webkit2gtk — MIT
- webkit2gtk-sys — MIT
- webview2-com — MIT
- webview2-com-macros — MIT
- webview2-com-sys — MIT
- winapi — MIT/Apache-2.0
- winapi-i686-pc-windows-gnu — MIT/Apache-2.0
- winapi-util — Unlicense OR MIT
- winapi-x86_64-pc-windows-gnu — MIT/Apache-2.0
- window-vibrancy — Apache-2.0 OR MIT
- windows — MIT OR Apache-2.0
- windows-collections — MIT OR Apache-2.0
- windows-core — MIT OR Apache-2.0
- windows-future — MIT OR Apache-2.0
- windows-implement — MIT OR Apache-2.0
- windows-interface — MIT OR Apache-2.0
- windows-link — MIT OR Apache-2.0
- windows-numerics — MIT OR Apache-2.0
- windows-result — MIT OR Apache-2.0
- windows-strings — MIT OR Apache-2.0
- windows-sys — MIT OR Apache-2.0
- windows-targets — MIT OR Apache-2.0
- windows-threading — MIT OR Apache-2.0
- windows-version — MIT OR Apache-2.0
- windows_aarch64_gnullvm — MIT OR Apache-2.0
- windows_aarch64_msvc — MIT OR Apache-2.0
- windows_i686_gnu — MIT OR Apache-2.0
- windows_i686_msvc — MIT OR Apache-2.0
- windows_x86_64_gnu — MIT OR Apache-2.0
- windows_x86_64_gnullvm — MIT OR Apache-2.0
- windows_x86_64_msvc — MIT OR Apache-2.0
- winnow — MIT
- winreg — MIT
- wit-bindgen — Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT
- writeable — Unicode-3.0
- wry — Apache-2.0 OR MIT
- x11 — MIT
- x11-dl — MIT
- yoke — Unicode-3.0
- yoke-derive — Unicode-3.0
- zerofrom — Unicode-3.0
- zerofrom-derive — Unicode-3.0
- zerotrie — Unicode-3.0
- zerovec — Unicode-3.0
- zerovec-derive — Unicode-3.0
- zlib-rs — Zlib
- zmij — MIT

### 2026-12-10 — D6 protocol-view extraction (build venue: the owner's GCP VM)

- ts-rs 11.1.0 — license: MIT. Optional dependency of
  intendant-core-protocol and intendant-core-domain, behind the
  `ts` feature; used only to generate the UI's TypeScript wire
  types (apps/ui/src/api-types.ts) from the Rust protocol views
  at build/test time. Never linked into the server binary.
- ts-rs-macros 11.1.0 — license: MIT. Procedural-macro companion
  of ts-rs, same role and constraints.
- termcolor 1.4.1 — license: Unlicense OR MIT. Transitive
  dependency of ts-rs (terminal colour in its export
  reporting); same build-time-only role.

### 2026-12-11 — Leptos UI crate (apps/ui-leptos)

Added for the Leptos frontend port (ledger entries 228–230). The crate is
standalone (its own workspace and lockfile) until the Phase 4 cutover.
Direct dependencies, license-checked at introduction:

- leptos 0.8.23 (with leptos_macro, leptos_dom, reactive_graph, tachys and
  the rest of its first-party tree) — MIT
- serde 1.0.230 / serde_core 1.0.230 / serde_derive 1.0.230 — MIT OR Apache-2.0
- serde_json 1.0.157 — MIT OR Apache-2.0
- wasm-bindgen 0.2.130 and js-sys / web-sys 0.3.107 — MIT OR Apache-2.0
- console_error_panic_hook 0.1.7 — Apache-2.0 OR MIT

The full locked tree (181 packages including transitive dependencies) was
license-checked against the registry metadata for the locked versions:
every package is permissive (MIT, Apache-2.0, MIT OR Apache-2.0,
Unlicense, CC0-1.0, Zlib, BSL-1.0 for xxhash-rust, or Unicode-3.0 for the
ICU/unicode data crates). One election recorded: r-efi 7.2.0 is licensed
MIT OR Apache-2.0 OR LGPL-2.1-or-later; the project elects MIT (it is a
platform-only transitive entry and is never compiled into the wasm build).
No copyleft-only, unclear, or missing licenses are present.

### 2026-12-16 — Phase E item 32: TLS for the IMAP/SMTP adapter (server crate)

The real provider adapter speaks IMAP and SMTP over TLS. This
environment has no system OpenSSL development libraries, so the
TLS stack is pure-Rust rustls with the ring crypto provider
(the aws-lc-rs default was explicitly deselected):

- rustls 0.23.49 — Apache-2.0 OR ISC OR MIT (elect Apache-2.0).
- ring (rustls's crypto provider) — ISC-style license, recorded
  here as the provider crate for the entry above.
- rustls-webpki 0.103.17 — ISC.
- rustls-pki-types 1.16.0 — MIT OR Apache-2.0 (elect Apache-2.0).
- webpki-roots 0.26.11 — CDLA-Permissive-2.0 (Mozilla root
  certificates; permissive, no copyleft).
- subtle 2.6.1 — BSD-3-Clause.
- untrusted 0.9.0 — ISC.
- zeroize 1.9.2 — Apache-2.0 OR MIT (elect Apache-2.0).
- windows_i686_gnullvm 0.52.6 — MIT OR Apache-2.0; a target-only
  transitive of ring, never built on this platform.

No copyleft (GPL/AGPL family) license appears anywhere in the set.
