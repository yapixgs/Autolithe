{
  description = "Amorce d'Autolithe : la machine NixOS sur laquelle le noyau démarre.";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

  outputs = { nixpkgs, ... }: {
    nixosConfigurations.amorce = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [ ./machine.nix ];
    };
    # Image qcow2 de la VM : `nix build .#image`.
    packages.x86_64-linux.image =
      (nixpkgs.lib.nixosSystem {
        system = "x86_64-linux";
        modules = [ ./machine.nix ];
      }).config.system.build.images.qemu;
  };
}
