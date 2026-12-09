# Politique de confidentialité de Sauge

Sauge est une application de bureau qui fonctionne entièrement sur votre ordinateur. Cette page
dit ce qu'elle fait des données. Elle a été écrite à partir du code source de ce dépôt, pas de
mémoire, et elle change quand le code change.

## Ce que Sauge collecte

Rien. Sauge n'a ni compte, ni télémétrie, ni mesure d'audience, ni rapport de plantage. Aucune
donnée de santé, aucun document et aucune question ne quitte l'ordinateur.

## Connexions réseau

Sauge ne se connecte à Internet que pour trois téléchargements, toujours en lecture :

1. **Le modèle MedGemma 2**, chez Hugging Face (`huggingface.co`), une seule fois, quand vous
   cliquez sur « Télécharger » après avoir accepté les conditions de Google. Hugging Face peut
   rediriger vers ses serveurs de fichiers. Ces services reçoivent, comme pour tout
   téléchargement, votre adresse IP et la date. Sauge ne leur envoie rien d'autre.
2. **Les fiches vérifiées**, depuis `dl.breizhzion.com`, à la fin de ce même téléchargement, puis
   seulement quand vous le demandez dans l'écran « Fiches vérifiées ». Sauge lit un manifeste
   signé et, s'il est plus récent, la base de fiches. La requête ne porte que le nom « Sauge »
   comme agent ; le serveur voit votre adresse IP et la date.
3. Rien d'autre : pas de vérification de mise à jour du logiciel, pas de contenu distant.

Le moteur qui fait tourner le modèle (`llama-server`) est lancé par Sauge et n'écoute que sur
`127.0.0.1`, sur un port tiré au hasard et protégé par une clé tirée au hasard : il n'est pas
joignable depuis le réseau.

Les liens vers les conditions de Google s'ouvrent dans votre navigateur, jamais dans Sauge.

## Ce que Sauge écrit sur le disque

Dans le dossier de données de l'application, sur cet ordinateur seulement (sous Windows
`%LOCALAPPDATA%\org.breizhzion.sauge.desktop`, profil local et jamais itinérant ; sous Linux
`~/.local/share/org.breizhzion.sauge.desktop`) :

- la base du foyer (`foyer.sqlite`) : personnes, documents, analyses, journal, rappels ;
- les documents que vous importez ;
- le modèle téléchargé et un fichier de mentions sur ses conditions ;
- la base de fiches vérifiées, si elle a été téléchargée.

Dans le dossier de configuration (sous Windows `%APPDATA%\org.breizhzion.sauge.desktop`, sous
Linux `~/.config/org.breizhzion.sauge.desktop`) : l'acceptation des conditions du modèle.

Ces fichiers ne sont pas chiffrés par Sauge : protégez la session de votre ordinateur. La
sauvegarde, elle, est chiffrée par une phrase de passe que vous choisissez et que Sauge ne garde
pas. Elle est écrite à l'endroit que vous désignez, et nulle part ailleurs.

## Ce que Sauge ne fait pas

Sauge n'est pas un dispositif médical. Il ne pose aucun diagnostic et ne recommande aucun
traitement.

## Contact

BREIZHZION, contact@breizhzion.com.
