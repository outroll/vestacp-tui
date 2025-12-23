# from https://github.com/cpu/rust-flake

{
  inputs = {
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    flake-parts.url = "github:hercules-ci/flake-parts";
    rust-overlay.url = "github:oxalica/rust-overlay";
  };

  outputs =
    inputs:
    inputs.flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      perSystem =
        {
          config,
          self',
          pkgs,
          lib,
          system,
          ...
        }:
        let
          # Package dependencies
          runtimeDeps = with pkgs; [ ];
          buildDeps = with pkgs; [
            # used with -sys crates. We're not gonna use any
            # pkg-config
            rustPlatform.bindgenHook
          ];
          devDeps = with pkgs; [
            rust-analyzer
            python3 # for dev test server and scripts
          ];

          # Read from bin crate since that's what we're building
          cargoToml = builtins.fromTOML (builtins.readFile ./crates/bin/Cargo.toml);
          msrv = cargoToml.package.rust-version;

          # Fully static binary for all Linux distributions
          # Using pkgs.pkgsStatic provides musl libc and statically links everything
          rustPackageStatic =
            features:
            (pkgs.pkgsStatic.makeRustPlatform {
              cargo = pkgs.pkgsStatic.rust-bin.stable.latest.minimal;
              rustc = pkgs.pkgsStatic.rust-bin.stable.latest.minimal;
            }).buildRustPackage
              {
                inherit (cargoToml.package) name version;
                src = ./.;
                cargoLock.lockFile = ./Cargo.lock;
                buildFeatures = features;
                nativeBuildInputs = with pkgs.pkgsStatic; [ rustPlatform.bindgenHook ];
                doCheck = false;
                dontAutoPatchelf = true;
              };

          mkDevShell =
            rustc:
            pkgs.mkShell {
              shellHook = ''
                export RUST_SRC_PATH=${pkgs.rustPlatform.rustLibSrc}
              '';
              buildInputs = runtimeDeps;
              nativeBuildInputs = buildDeps ++ devDeps ++ [ rustc ];
            };
        in
        {
          _module.args.pkgs = import inputs.nixpkgs {
            inherit system;
            overlays = [ (import inputs.rust-overlay) ];
          };

          packages.default = self'.packages.vestacp-tui;
          devShells.default = self'.devShells.stable;

          # Fully static binary for universal Linux distribution support
          packages.vestacp-tui = (rustPackageStatic "");

          # Cross-compilation targets for releases
          packages.vestacp-tui-x86_64-unknown-linux-musl = self'.packages.vestacp-tui;

          packages.vestacp-tui-i686-unknown-linux-musl =
            let
              crossPkgs = import inputs.nixpkgs {
                inherit system;
                crossSystem = {
                  config = "i686-unknown-linux-musl";
                };
                overlays = [ (import inputs.rust-overlay) ];
              };
            in
            (crossPkgs.pkgsStatic.makeRustPlatform {
              cargo = crossPkgs.pkgsStatic.rust-bin.stable.latest.minimal;
              rustc = crossPkgs.pkgsStatic.rust-bin.stable.latest.minimal;
            }).buildRustPackage
              {
                inherit (cargoToml.package) name version;
                src = ./.;
                cargoLock.lockFile = ./Cargo.lock;
                buildFeatures = "";
                nativeBuildInputs = with crossPkgs.pkgsStatic; [ rustPlatform.bindgenHook ];
                doCheck = false;
                dontAutoPatchelf = true;
              };

          packages.vestacp-tui-aarch64-unknown-linux-musl =
            let
              crossPkgs = import inputs.nixpkgs {
                inherit system;
                crossSystem = {
                  config = "aarch64-unknown-linux-musl";
                };
                overlays = [ (import inputs.rust-overlay) ];
              };
            in
            (crossPkgs.pkgsStatic.makeRustPlatform {
              cargo = crossPkgs.pkgsStatic.rust-bin.stable.latest.minimal;
              rustc = crossPkgs.pkgsStatic.rust-bin.stable.latest.minimal;
            }).buildRustPackage
              {
                inherit (cargoToml.package) name version;
                src = ./.;
                cargoLock.lockFile = ./Cargo.lock;
                buildFeatures = "";
                nativeBuildInputs = with crossPkgs.pkgsStatic; [ rustPlatform.bindgenHook ];
                doCheck = false;
                dontAutoPatchelf = true;
              };

          devShells.nightly = (
            mkDevShell (pkgs.rust-bin.selectLatestNightlyWith (toolchain: toolchain.default))
          );
          devShells.stable = (mkDevShell pkgs.rust-bin.stable.latest.default);
          devShells.msrv = (mkDevShell pkgs.rust-bin.stable.${msrv}.default);
        };
    };
}
