{
  description = "Hundreds of file, image, PDF, audio, data and developer tools in one small binary, with a built-in MCP server";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forEach =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );
      manifest = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package;
    in
    {
      packages = forEach (
        pkgs:
        let
          toolchain = pkgs.rust-bin.stable.${manifest.rust-version}.minimal;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = toolchain;
            rustc = toolchain;
          };
        in
        rec {
        kimoyo = rustPlatform.buildRustPackage {
          pname = "kimoyo";
          inherit (manifest) version;
          src = pkgs.lib.fileset.toSource {
            root = ./.;
            fileset = pkgs.lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./src
              ./vendor
              ./assets
              ./docs/formats.md
              ./docs/limitations.md
            ];
          };
          cargoLock.lockFile = ./Cargo.lock;
          doCheck = false;
          meta = {
            description = manifest.description;
            homepage = "https://kimoyo.pulkit.page";
            license = pkgs.lib.licenses.mit;
            mainProgram = "kimoyo";
          };
        };
        default = kimoyo;
      }
      );

      apps = forEach (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.kimoyo}/bin/kimoyo";
        };
      });
    };
}
