{
  description = "Hundreds of file, image, PDF, audio, data and developer tools in one small binary, with a built-in MCP server";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forEach = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      manifest = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).package;
    in
    {
      packages = forEach (pkgs: rec {
        kimoyo = pkgs.rustPlatform.buildRustPackage {
          pname = "kimoyo";
          inherit (manifest) version;
          src = pkgs.lib.fileset.toSource {
            root = ./.;
            fileset = pkgs.lib.fileset.unions [
              ./Cargo.toml
              ./Cargo.lock
              ./src
              ./assets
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
      });

      apps = forEach (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.kimoyo}/bin/kimoyo";
        };
      });
    };
}
