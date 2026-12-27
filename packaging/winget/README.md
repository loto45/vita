# Package Manager Distribution

Each GitHub Release automatically publishes verified archives, `SHA256SUMS.txt`, SLSA build provenance attestations, and ready-to-use manifests:

- **Scoop (Windows)**: `vita.json` attached to every release.
  ```powershell
  scoop install https://github.com/loto45/vita/releases/latest/download/vita.json
  ```
- **Homebrew (macOS / Linux)**: `vita.rb` attached to every release.
  ```sh
  curl -fsSLO https://github.com/loto45/vita/releases/latest/download/vita.rb
  brew install --formula ./vita.rb
  ```
- **Winget (Windows)**: To submit a new release to `microsoft/winget-pkgs`, generate the multi-file manifest with `wingetcreate`:
  ```powershell
  wingetcreate new https://github.com/loto45/vita/releases/download/v1.0.0/vita-v1.0.0-x86_64-pc-windows-msvc.zip
  ```
- **SLSA Provenance Verification**:
  ```sh
  gh attestation verify vita-v1.0.0-x86_64-pc-windows-msvc.zip --repo loto45/vita
  ```
