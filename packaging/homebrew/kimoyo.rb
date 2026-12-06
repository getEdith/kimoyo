class Kimoyo < Formula
  desc "Hundreds of file, image, PDF, audio and data tools with an MCP server"
  homepage "https://kimoyo.pulkit.page"
  version "@VERSION@"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/pulkitxm/kimoyo/releases/download/v#{version}/kimoyo-macos-aarch64",
          verified: "github.com/pulkitxm/kimoyo/"
      sha256 "@SHA256_MACOS_AARCH64@"
    end
    on_intel do
      url "https://github.com/pulkitxm/kimoyo/releases/download/v#{version}/kimoyo-macos-x86_64",
          verified: "github.com/pulkitxm/kimoyo/"
      sha256 "@SHA256_MACOS_X86_64@"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/pulkitxm/kimoyo/releases/download/v#{version}/kimoyo-linux-aarch64",
          verified: "github.com/pulkitxm/kimoyo/"
      sha256 "@SHA256_LINUX_AARCH64@"
    end
    on_intel do
      url "https://github.com/pulkitxm/kimoyo/releases/download/v#{version}/kimoyo-linux-x86_64",
          verified: "github.com/pulkitxm/kimoyo/"
      sha256 "@SHA256_LINUX_X86_64@"
    end
  end

  livecheck do
    url :stable
    strategy :github_latest
  end

  def install
    bin.install Dir["kimoyo-*"].fetch(0) => "kimoyo"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/kimoyo --version")
    assert_equal "hello-world", pipe_output("#{bin}/kimoyo kebab-case", "Hello World").strip
  end
end
