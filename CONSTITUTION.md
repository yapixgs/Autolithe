# Constitution

Les règles que le système ne change pas tout seul. Les modifier demande une PR
validée par un humain.

1. **Tout est une brique.** Rien n'entre dans le système sans `brique.toml` conforme.
2. **La boucle avant tout.** Une brique n'est acceptée que si elle passe, dans l'ordre,
   la conformité, la propreté et la vérification. Aucune étape ne se saute.
3. **Immuabilité.** On ne modifie pas une brique publiée : on publie une nouvelle
   version. Un contrat cassé impose une nouvelle version majeure.
4. **Droits minimaux.** Ce qui n'est pas dans `[droits]` est refusé. Une brique ne
   peut pas élargir ses propres droits.
5. **Secrets aveugles.** Une brique ne voit jamais un secret, seulement sa référence.
6. **Le noyau est gardé.** Toute modification du noyau ou de cette Constitution passe
   par une PR validée par un humain. Les agents proposent, ils n'imposent pas.
7. **Tout se trace.** Chaque action importante publie un événement sur un topic.
