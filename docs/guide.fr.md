# OR Background AI : guide

[In English](guide.en.md)

L'extension supprime, floute ou remplace ce qui est derrière vous, sans fond vert.
Tout est calculé sur votre ordinateur : aucune image n'en sort, et l'extension
n'utilise jamais le réseau.

> **Pas encore de modèle.** L'extension a besoin d'un modèle qui trouve une
> personne dans une image, et aucun n'est fourni pour l'instant
> ([pourquoi, en anglais](MODELS.md)). Sans modèle, elle laisse l'image telle quelle
> et une notification le dit.

## L'utiliser

1. Installez l'extension dans **Paramètres > Extensions** et activez-la.
2. Dans **Production**, choisissez votre caméra et ajoutez **OR Background AI** à
   ses filtres.
3. Changez les réglages dans le fichier décrit plus bas.

Elle agit sur les sources dont l'image arrive en mémoire : une caméra, une image,
une vidéo. Un écran ou une fenêtre capturés sur la carte graphique ne peuvent pas
être filtrés, et l'inspecteur d'OpenRecord le dit.

## Réglages

OpenRecord ne sait pas encore afficher les réglages d'un tel filtre. Ils sont dans
`settings.json`, dans le dossier de données de l'extension : **Paramètres >
Extensions > Ouvrir le dossier des extensions**, puis
`data/studio.openrecord.background-ai`. Le fichier est écrit au premier démarrage
de l'extension. Enregistrez-le : elle suit en 2 secondes environ. Les réglages sont les mêmes pour toutes les sources.

| Réglage | Valeurs | Effet |
|---|---|---|
| `background` | `"blur"`, `"transparent"`, `"color"`, `"picture"` | ce qui est derrière vous : flou, rien, une couleur ou une image. Transparent laisse voir la scène en dessous |
| `blur` | 0 à 100 | force du flou |
| `color` | `"#rrggbb"` | la couleur derrière vous |
| `picture` | un nom de fichier | votre image : mettez-la dans le même dossier, ou écrivez son chemin complet avec des `/`. PNG, JPEG ou WebP. Elle remplit l'image et est coupée à sa forme |
| `sensitivity` | 0 à 100 | plus haut, elle garde davantage ce qui est douteux. Montez-la si une partie de vous disparaît, baissez-la si un bout de la pièce reste |
| `feather` | 0 à 100 | douceur du bord |
| `smoothing` | 0 à 100 | calme un bord qui tremble. Ce qui bouge est toujours suivi aussitôt |
| `edges` | `true`, `false` | ajuster le masque aux contours de l'image |
| `mode` | `"performance"`, `"balanced"`, `"quality"` | voir plus bas |
| `inference-size` | 0, ou 64 à 1024 | grand côté, en pixels, de l'image donnée au modèle. 0 laisse le mode choisir. Seulement pour un modèle qui accepte toutes les tailles |

| Mode | Masques par seconde, au plus | Le modèle se repose | Le masque est ajusté à |
|---|---|---|---|
| `performance` | environ 15 | 3 fois le temps de son travail | 256 pixels |
| `balanced` | environ 30 | autant que son travail | 384 pixels |
| `quality` | environ 60 | jamais | 512 pixels |

Entre deux masques, le dernier est ajusté à la nouvelle image. Quand l'image ne
change presque pas, le dernier masque ressert et le modèle ne fait rien.

## Bon à savoir

- Tant que le premier masque n'est pas là, tout est arrière-plan : votre pièce
  n'est pas montrée pendant le chargement du modèle. OpenRecord peut lui-même
  montrer la source sans le filtre un instant, au démarrage, quand l'extension est
  lente ou quand elle s'arrête. **Ne comptez pas sur cette extension pour cacher ce qui ne
  doit pas être vu.**
- Une personne aussi claire que le mur derrière elle a un contour moins exact.
- Après un changement de réglage, une image fixe garde son aspect jusqu'à ce
  qu'elle soit filtrée de nouveau : enlevez le filtre et remettez-le.

## Notifications

| Texte | Que faire |
|---|---|
| Pas de modèle : il manque un fichier | vous n'avez rien fait de mal : voir le haut de cette page |
| Le modèle est inutilisable | le texte entre parenthèses dit pourquoi. Remplacez les fichiers : l'extension réessaie d'elle-même |
| Aucune image d'arrière-plan n'est réglée, ou elle est illisible | vérifiez `picture`. La couleur est affichée en attendant |
| `settings.json` : valeur refusée | les réglages nommés gardent leur première valeur |
| `settings.json` est illisible | il manque une virgule ou un guillemet. Supprimez le fichier et redémarrez l'extension pour en avoir un nouveau |
