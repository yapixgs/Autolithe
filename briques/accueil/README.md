# accueil

Brique **web** d'exemple (gabarit `web-rust`) : la page d'accueil d'Autolithe, un composant
`wasi:http/proxy` servi par le noyau, sans aucun accès au système ni requête sortante.

- `GET /` : la page d'accueil ;
- `GET /etat` : `{"etat":"nominal"}` en JSON ;
- tout autre chemin : 404.

Dans le pupitre : `/b/accueil/`.
