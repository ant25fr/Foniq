# À vérifier à la main

Lancer : `.\target\debug\foniq.exe`. Cocher ce qui marche ; sinon, noter à côté
ce qui se passe.

## Sampler

- [X] Charger un son, jouer : le potard **Volume** change le niveau.
- [X] Tirer vers le haut ou le bas les valeurs **Sensitivity**, **Slice** et **Gain**.
- [X] En mode Slice, déplacer une tranche à la souris : on entend la nouvelle coupe.
- [X] **Ctrl + clic gauche** dans l'onde, puis glisser : haut/bas zoome, gauche/droite fait défiler.
- [X] La ligne de zero crossing est visible, et le recalage évite les clics.
- [X] Envoyer l'onde au-dessus d'Arrange, puis la ramener sur la carte.
- [X] **Stretch** et **Freeze** : les grains s'animent et le son suit.
- [ ] Enregistrer, fermer, rouvrir : les réglages et les tranches sont conservés.

## Hybrid

- [X] La wavetable 3D s'affiche et suit les potards.
- [X] Le bouton **Library** ouvre la bibliothèque ; choisir une table change le son.
- [X] **Import…** un fichier WAV, puis **Échap** ferme la bibliothèque.
- [ ] Enregistrer, fermer, rouvrir : la table importée est toujours là.

## Analog Drums

- [X] Chaque pad joue, et la carte affiche son enveloppe et sa couleur.
- [X] Glisser les points de l'enveloppe : les potards suivent.
- [X] **Attack** à 0 : pas de clic sur une frappe seule.
- [ ] Mitrailler un pad : noter le pad qui craque : ............
- [Non] Après avoir mitraillé, survoler **CPU** : « Dropouts so far » ? Oui / Non
- [ ] Même mitraillage sur des haut-parleurs ou un casque filaire : craque ? Oui / Non

## Clavier d'ordinateur en Perform

- [X] **Ctrl+Alt+K** active le clavier, en Perform.
- [X] Sur une piste d'instrument, les lettres jouent des notes, sans lancer de clip.
- [X] **Z / X** changent l'octave, **C / V** la vélocité.
- [X] Sur AZERTY, les touches jouées tombent là où la main les attend.
- [Elle est rejouée dans la nouvelle vue] Aucune note ne reste coincée en changeant de vue touche enfoncée.
- [ ] Clavier désactivé : les touches relancent les clips comme avant.
