# Amorce

La machine NixOS sur laquelle Autolithe démarre, en attendant qu'il gère lui-même
ses machines. Tout est déclaré dans [`machine.nix`](machine.nix).

## Construire l'image

```sh
nix build .#image
qemu-img convert -c -O qcow2 result/*.qcow2 amorce-base.qcow2   # compressée
```

## Installer sur l'hôte (Cumulus)

```sh
# image de base en lecture seule + disque de 40 Gio qui s'y appuie
qemu-img create -f qcow2 -F qcow2 -b amorce-base.qcow2 /var/lib/autolithe/amorce.qcow2 40G
sudo cp autolithe-amorce.service /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now autolithe-amorce
ssh -i ~/.ssh/autolithe_vm -p 2223 autolithe@127.0.0.1
```

## Mettre à jour la machine

Pas de modification à la main : on change `machine.nix`, puis depuis la VM
`sudo nixos-rebuild switch --flake .#amorce`.
