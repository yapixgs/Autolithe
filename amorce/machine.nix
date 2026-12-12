# La machine d'amorce : NixOS minimal, tout déclaré ici, rien à la main.
{ modulesPath, pkgs, ... }:
{
  imports = [ "${modulesPath}/profiles/qemu-guest.nix" ];

  networking.hostName = "amorce";
  time.timeZone = "Europe/Paris";
  i18n.defaultLocale = "fr_FR.UTF-8";
  console.keyMap = "fr";

  boot.loader.grub.device = "/dev/vda";
  fileSystems."/" = { device = "/dev/disk/by-label/nixos"; fsType = "ext4"; autoResize = true; };
  boot.growPartition = true;

  services.qemuGuest.enable = true;
  services.openssh = {
    enable = true;
    settings = { PasswordAuthentication = false; PermitRootLogin = "no"; };
  };

  users.mutableUsers = false;
  users.users.autolithe = {
    isNormalUser = true;
    extraGroups = [ "wheel" ];
    openssh.authorizedKeys.keys = [
      "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIDqqWemlaNsh33nDnnXwLfYGGcw1f0KQ8jAGhC9XtiId cumulus->autolithe-vm"
    ];
  };
  security.sudo.wheelNeedsPassword = false;

  nix.settings = {
    experimental-features = [ "nix-command" "flakes" ];
    trusted-users = [ "@wheel" ];
  };
  nix.gc = { automatic = true; dates = "weekly"; options = "--delete-older-than 14d"; };

  # Podman pour les briques externes (étape 4) ; le reste viendra par Autolithe.
  virtualisation.podman.enable = true;
  environment.systemPackages = with pkgs; [ git curl jq htop ];

  zramSwap.enable = true;
  system.stateVersion = "26.05";
}
