# bonjour

Brique d'exemple et de test du noyau.

- `saluer(qui: salutation) -> result<string, string>` : `{"qui": {"nom": "Yann", "langue": "fr"}}` → `{"ok": "Bonjour, Yann !"}`.
- `tourner()` : boucle sans fin, arrêtée par le quota de carburant.

```sh
al verifier briques/bonjour      # construit le composant
al run briques/bonjour saluer '{"qui": {"nom": "Yann", "langue": "fr"}}'
```
