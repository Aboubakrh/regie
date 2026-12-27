import type { Patch } from "../../domain/types";

/** Dix idées pour ne pas démarrer devant une page vide. */
export const STARTER_IDEAS: Patch<"content">[] = [
  { title: "Pourquoi ton app marche chez toi et pas ailleurs", hook: "Ton code est bon. C’est ton ordinateur qui te ment." },
  { title: "Un index SQL expliqué avec un livre", hook: "Ta base lit un million de lignes pour en trouver une seule." },
  { title: "Ce qui se passe quand tu tapes une adresse web", hook: "En moins d’une seconde, plusieurs machines viennent de travailler pour toi." },
  { title: "Git : annuler sans tout casser", hook: "Tu as fait une erreur dans Git ? Ne supprime surtout pas le dossier." },
  { title: "Comment un mot de passe est vraiment stocké", hook: "Un site sérieux ne connaît pas ton mot de passe." },
  { title: "La complexité d’un algorithme en 60 secondes", hook: "Ces deux programmes donnent le même résultat. L’un des deux va s’effondrer." },
  { title: "J’ai construit une app qui se synchronise sans cloud", hook: "Mes deux PC se parlent, sans aucun serveur entre les deux." },
  { title: "Ce que l’IA écrit mal quand elle code", hook: "Le code de l’IA fonctionne. C’est justement là qu’il faut se méfier." },
  { title: "Une API expliquée au restaurant", hook: "Tu utilises des API toute la journée sans le savoir." },
  { title: "Les erreurs de mon premier projet", hook: "Si je devais recommencer, je ne coderais rien la première semaine." },
];
