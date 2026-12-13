{
  description = "Autolithe : le monolithe qui se construit lui-même.";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { nixpkgs, rust-overlay, ... }:
    let
      systeme = "x86_64-linux";
      pkgs = import nixpkgs { system = systeme; overlays = [ rust-overlay.overlays.default ]; };
      # La même chaîne que rust-toolchain.toml (avec la cible wasm32-wasip2).
      rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
      plateforme = pkgs.makeRustPlatform { cargo = rust; rustc = rust; };
    in
    {
      # `nix build` : le binaire `al`.
      packages.${systeme}.default = plateforme.buildRustPackage {
        pname = "autolithe";
        version = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
        src = pkgs.lib.cleanSourceWith {
          src = ./.;
          filter = chemin: _type: !(pkgs.lib.hasInfix "/target" chemin || pkgs.lib.hasInfix "/amorce" chemin);
        };
        cargoLock.lockFile = ./Cargo.lock;
        cargoBuildFlags = [ "--package" "al-cli" ];
        # Les tests construisent des briques WebAssembly avec cargo (réseau) :
        # ils tournent dans `al verifier .`, pas dans le bac à sable de Nix.
        doCheck = false;
        meta.mainProgram = "al";
      };

      # `nix develop` : tout ce qu'il faut pour `al verifier .`.
      devShells.${systeme}.default = pkgs.mkShell {
        packages = [ rust pkgs.gcc pkgs.git ];
      };
    };
}
