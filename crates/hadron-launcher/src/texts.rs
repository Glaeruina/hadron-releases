//! Les textes du launcher, dans les cinq langues du jeu. Ils sont à nous : ils marchent sans la ROM
//! Europe.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Fr,
    De,
    Es,
    It,
}

impl Lang {
    pub const ALL: [Lang; 5] = [Lang::En, Lang::Fr, Lang::De, Lang::Es, Lang::It];

    /// Son nom, dans sa langue.
    pub fn name(self) -> &'static str {
        ["English", "Français", "Deutsch", "Español", "Italiano"][self as usize]
    }

    /// Son code, celui des nouveautés d'un paquet.
    pub fn code(self) -> &'static str {
        ["en", "fr", "de", "es", "it"][self as usize]
    }

    /// Sa valeur dans `reglages.toml` (`hadron_client::enhancements::Language`).
    pub fn game_name(self) -> &'static str {
        ["english", "french", "german", "spanish", "italian"][self as usize]
    }
}

/// Un texte : anglais, français, allemand, espagnol, italien.
pub struct Text(pub [&'static str; 5]);

impl Text {
    pub fn get(&self, lang: Lang) -> &'static str {
        self.0[lang as usize]
    }

    /// Le texte, `{}` remplacé par `value`.
    pub fn with(&self, lang: Lang, value: &str) -> String {
        self.get(lang).replace("{}", value)
    }
}

/// Déclare les textes, et leur liste pour les tests.
macro_rules! texts {
    ($($name:ident = $all:expr;)*) => {
        $(pub const $name: Text = Text($all);)*
        #[cfg(test)]
        const ALL_TEXTS: &[(&str, Text)] = &[$((stringify!($name), $name)),*];
    };
}

texts! {
    TITLE = ["Your copy of the game", "Votre copie du jeu", "Dein Exemplar des Spiels", "Tu copia del juego", "La tua copia del gioco"];
    INTRO = ["Hadron contains nothing from the game: it reads everything from your own copy, which is never changed or sent anywhere.", "Hadron ne contient rien du jeu : il lit tout dans votre copie, qui n'est jamais modifiée ni envoyée.", "Hadron enthält nichts aus dem Spiel: Es liest alles aus deinem Exemplar, das nie verändert oder verschickt wird.", "Hadron no contiene nada del juego: lo lee todo de tu copia, que nunca se modifica ni se envía.", "Hadron non contiene nulla del gioco: legge tutto dalla tua copia, che non viene mai modificata né inviata."];
    USA = ["USA version", "Version USA", "USA-Version", "Versión USA", "Versione USA"];
    EUROPE = ["Europe version", "Version Europe", "Europa-Version", "Versión Europa", "Versione Europa"];
    REQUIRED = ["Required", "Obligatoire", "Erforderlich", "Obligatoria", "Obbligatoria"];
    OPTIONAL = ["Optional", "Facultative", "Optional", "Opcional", "Facoltativa"];
    USA_WHY = ["The game itself, in English.", "Le jeu lui-même, en anglais.", "Das Spiel selbst, auf Englisch.", "El juego en sí, en inglés.", "Il gioco stesso, in inglese."];
    EUROPE_WHY = ["Adds French, German, Spanish and Italian. Can be added later.", "Ajoute le français, l'allemand, l'espagnol et l'italien. Peut s'ajouter plus tard.", "Fügt Französisch, Deutsch, Spanisch und Italienisch hinzu. Auch später möglich.", "Añade francés, alemán, español e italiano. Se puede añadir más tarde.", "Aggiunge francese, tedesco, spagnolo e italiano. Si può aggiungere dopo."];
    VERIFIED = ["Verified", "Vérifiée", "Geprüft", "Verificada", "Verificata"];
    IN_PLACE = ["In place", "En place", "Vorhanden", "En su sitio", "Presente"];
    CHECKING = ["Checking…", "Vérification…", "Wird geprüft…", "Comprobando…", "Verifica…"];
    SEARCHING = ["Searching Downloads, Desktop and Documents…", "Recherche dans Téléchargements, Bureau et Documents…", "Suche in Downloads, Desktop und Dokumente…", "Buscando en Descargas, Escritorio y Documentos…", "Ricerca in Download, Desktop e Documenti…"];
    MISSING = ["Not found. Choose the .nds file or drop it here.", "Pas trouvée. Choisissez le fichier .nds ou déposez-le ici.", "Nicht gefunden. Die .nds-Datei wählen oder hier ablegen.", "No encontrada. Elige el archivo .nds o suéltalo aquí.", "Non trovata. Scegli il file .nds o trascinalo qui."];
    WRONG = ["Not the expected file: modified, shortened or from another region.", "Ce n'est pas le bon fichier : modifié, raccourci ou d'une autre région.", "Nicht die richtige Datei: verändert, gekürzt oder aus einer anderen Region.", "No es el archivo esperado: modificado, recortado o de otra región.", "Non è il file previsto: modificato, accorciato o di un'altra regione."];
    CHOOSE = ["Choose…", "Choisir…", "Wählen…", "Elegir…", "Scegli…"];
    CHANGE = ["Change", "Changer", "Ändern", "Cambiar", "Cambia"];
    FOLDER = ["Install in", "Installer dans", "Installieren in", "Instalar en", "Installa in"];
    SHORTCUT = ["Desktop shortcut", "Raccourci sur le bureau", "Desktop-Verknüpfung", "Acceso directo en el escritorio", "Collegamento sul desktop"];
    INSTALL = ["Install", "Installer", "Installieren", "Instalar", "Installa"];
    INSTALLING = ["Installing", "Installation", "Installation", "Instalación", "Installazione"];
    INSTALLING_WHY = ["Your copy is checked, then copied into the Hadron folder.", "Votre copie est vérifiée, puis copiée dans le dossier de Hadron.", "Dein Exemplar wird geprüft und in den Hadron-Ordner kopiert.", "Tu copia se comprueba y se copia en la carpeta de Hadron.", "La tua copia viene verificata e copiata nella cartella di Hadron."];
    NO_PACKAGE = ["The game program is missing. Download the full installer again.", "Il manque le programme du jeu. Reprenez l'installateur complet.", "Das Spielprogramm fehlt. Lade das vollständige Installationsprogramm erneut.", "Falta el programa del juego. Vuelve a descargar el instalador completo.", "Manca il programma del gioco. Scarica di nuovo l'installatore completo."];
    PLAY = ["Play", "Jouer", "Spielen", "Jugar", "Gioca"];
    START = ["Start the game", "Lancer le jeu", "Spiel starten", "Iniciar el juego", "Avvia il gioco"];
    LAST_GAME = ["Last game", "Dernière partie", "Letzter Spielstand", "Última partida", "Ultima partita"];
    SAVE_AND_DAY = ["Save {}, day {}", "Partie {}, jour {}", "Spielstand {}, Tag {}", "Partida {}, día {}", "Partita {}, giorno {}"];
    READY = ["Ready to play", "Prêt à jouer", "Bereit zum Spielen", "Listo para jugar", "Pronto per giocare"];
    PLAYING = ["Game running", "Jeu en cours", "Spiel läuft", "Juego en marcha", "Gioco in corso"];
    UPDATES = ["Updates", "Mises à jour", "Updates", "Actualizaciones", "Aggiornamenti"];
    FILES = ["Game files", "Fichiers du jeu", "Spieldateien", "Archivos del juego", "File di gioco"];
    LANGUAGE = ["Language", "Langue", "Sprache", "Idioma", "Lingua"];
    UP_TO_DATE = ["Hadron is up to date", "Hadron est à jour", "Hadron ist aktuell", "Hadron está al día", "Hadron è aggiornato"];
    UPDATE_READY = ["Version {} is ready", "La version {} est prête", "Version {} ist bereit", "La versión {} está lista", "La versione {} è pronta"];
    UPDATE_AUTO = ["Hadron looks for updates every time the launcher opens.", "Hadron cherche les mises à jour à chaque ouverture du launcher.", "Hadron sucht bei jedem Start des Launchers nach Updates.", "Hadron busca actualizaciones cada vez que se abre el launcher.", "Hadron cerca gli aggiornamenti a ogni apertura del launcher."];
    LOOKING = ["Looking for an update…", "Recherche d'une mise à jour…", "Suche nach einem Update…", "Buscando una actualización…", "Ricerca di un aggiornamento…"];
    UNREACHABLE = ["Updates cannot be reached for now", "Mises à jour injoignables pour l'instant", "Updates sind gerade nicht erreichbar", "Actualizaciones no disponibles por ahora", "Aggiornamenti non raggiungibili per ora"];
    LOOK_AGAIN = ["Check now", "Rechercher", "Jetzt suchen", "Buscar ahora", "Cerca ora"];
    UPDATE = ["Update", "Mettre à jour", "Aktualisieren", "Actualizar", "Aggiorna"];
    UPDATING = ["Updating", "Mise à jour", "Aktualisierung", "Actualización", "Aggiornamento"];
    BAD_UPDATE = ["This update file is damaged or does not come from Hadron. Nothing was changed.", "Ce fichier de mise à jour est abîmé ou ne vient pas de Hadron. Rien n'a été changé.", "Diese Update-Datei ist beschädigt oder stammt nicht von Hadron. Nichts wurde geändert.", "Este archivo de actualización está dañado o no es de Hadron. No se ha cambiado nada.", "Questo file di aggiornamento è danneggiato o non è di Hadron. Nulla è stato cambiato."];
    KEEP = ["Your saves and settings are kept.", "Vos parties et vos réglages sont conservés.", "Spielstände und Einstellungen bleiben erhalten.", "Se conservan tus partidas y ajustes.", "Partite e impostazioni restano."];
    NEWS = ["What's new in {}", "Nouveautés de la {}", "Neu in {}", "Novedades de la {}", "Novità della {}"];
    SAVES = ["Saves", "Parties", "Spielstände", "Partidas", "Partite"];
    OPEN_FOLDER = ["Open the folder", "Ouvrir le dossier", "Ordner öffnen", "Abrir la carpeta", "Apri la cartella"];
    REPAIR = ["Check and repair", "Vérifier et réparer", "Prüfen und reparieren", "Comprobar y reparar", "Verifica e ripara"];
    REPAIRED = ["Everything is in order.", "Tout est en ordre.", "Alles in Ordnung.", "Todo está en orden.", "È tutto a posto."];
    BACK_TO = ["Go back to {}", "Revenir à la {}", "Zurück zu {}", "Volver a la {}", "Torna alla {}"];
    ADD = ["Add…", "Ajouter…", "Hinzufügen…", "Añadir…", "Aggiungi…"];
    CLICK_LANGUAGE = ["The game has its own language setting (F1, Game).", "Le jeu a son propre réglage de langue (F1, Jeu).", "Das Spiel hat eine eigene Spracheinstellung (F1, Spiel).", "El juego tiene su propio ajuste de idioma (F1, Juego).", "Il gioco ha la sua impostazione della lingua (F1, Gioco)."];
    FAILED = ["That did not work.", "Cela n'a pas marché.", "Das hat nicht geklappt.", "No ha funcionado.", "Non ha funzionato."];
    STOPPED = ["The game stopped on an error.", "Le jeu s'est arrêté sur une erreur.", "Das Spiel wurde durch einen Fehler beendet.", "El juego se detuvo por un error.", "Il gioco si è fermato per un errore."];
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque texte est traduit partout, avec le même nombre de valeurs à remplir.
    #[test]
    fn every_text_speaks_five_languages() {
        for (name, text) in ALL_TEXTS {
            let holes = text.0[0].matches("{}").count();
            for t in text.0 {
                assert!(!t.trim().is_empty(), "{name}");
                assert_eq!(t.matches("{}").count(), holes, "{name} : {t}");
            }
        }
    }
}
