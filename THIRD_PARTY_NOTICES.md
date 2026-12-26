# Third-Party Notices and Legal Disclaimers

## Original Code
All source code in this repository is original work licensed under the MIT License (see `LICENSE`).

## Third-Party Rust Dependencies
Vita links against permissive open-source crates listed in `Cargo.lock`, including licenses such as:
- MIT
- Apache-2.0
- ISC
- BSD-3-Clause
- Zlib
- Unicode-3.0
- CDLA-Permissive-2.0
- 0BSD / Unlicense

Lua 5.4 is statically embedded via `mlua` and `lua-src` under the MIT License (Copyright © 1994–2024 Lua.org, PUC-Rio).

## External Runtimes and Community Plugins
Vita does not bundle or redistribute third-party programming language binaries or community plugins inside this repository. When invoked by the user, Vita downloads official runtime archives directly from their upstream providers or community Lua plugins from public GitHub repositories. Each downloaded runtime or community plugin remains subject to its own respective license and terms of use.

## Trademarks
All product names, language names, logos, and brands mentioned in this repository — including but not limited to Node.js, Go, Python, Java, OpenJDK, Eclipse Temurin, Rust, Zig, Bun, Deno, Kotlin, Gleam, Odin, Ruby, PHP, Elixir, .NET, `mise`, and `vfox` — are property of their respective owners. Vita is an independent open-source project and is not affiliated with, sponsored by, or endorsed by any of those organizations.
