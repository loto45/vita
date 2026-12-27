class Vita < Formula
  desc "Fast, reproducible runtime version, environment, and task manager written in Rust"
  homepage "https://github.com/loto45/vita"
  version "1.0.0"
  license "MIT"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/loto45/vita/releases/download/v1.0.0/vita-v1.0.0-aarch64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FROM_RELEASE_VITA_RB"
    else
      url "https://github.com/loto45/vita/releases/download/v1.0.0/vita-v1.0.0-x86_64-apple-darwin.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FROM_RELEASE_VITA_RB"
    end
  end

  on_linux do
    if Hardware::CPU.arm?
      url "https://github.com/loto45/vita/releases/download/v1.0.0/vita-v1.0.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FROM_RELEASE_VITA_RB"
    else
      url "https://github.com/loto45/vita/releases/download/v1.0.0/vita-v1.0.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "REPLACE_WITH_SHA256_FROM_RELEASE_VITA_RB"
    end
  end

  def install
    bin.install "vita"
    bin.install "vita-shim"
    generate_completions_from_executable(bin/"vita", "completion")
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/vita --version")
  end
end
