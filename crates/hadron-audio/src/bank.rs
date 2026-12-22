//! Une banque d'instruments et les ondes qu'elle joue, telles que le pilote les cherche au
//! départ d'une note (`SND_ReadInstDataArm7`, `SND_BankGetWaveDataArm7` ; EXP-057, pas 3e2).
//!
//! Image : la banque est un classeur ; l'instrument (le « programme ») choisit une page, la
//! note choisit une ligne de la page (pour une batterie ou un clavier partagé) ; la ligne dit
//! quelle onde jouer et comment (note de base, enveloppe, panoramique).

use hadron_formats::{
    Instrument, Sound, SoundArchive, Source, WaveFormat, read_bank, read_wave_archive,
};

use crate::AudioError;

/// L'en-tête d'une onde (12 octets recopiés dans le canal au départ d'une note), et où elle se
/// trouve dans l'archive son.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wave {
    /// 0 PCM 8 bits, 1 PCM 16 bits, 2 ADPCM (bits 29 et 30 de `SOUNDxCNT`).
    pub format: u8,
    pub looped: bool,
    pub rate: u16,
    /// Période d'un échantillon : la base du minuteur du canal (H-064).
    pub timer: u16,
    /// Début de la boucle et longueur, en mots de 4 octets (`SOUNDxPNT`, `SOUNDxLEN`).
    pub loop_start: u16,
    pub length: u32,
    /// Numéro de l'archive d'ondes (`SWAR`) dans l'archive son, et de l'onde dans celle-ci.
    pub archive: u16,
    pub index: u16,
}

/// Une banque : ses instruments, et les ondes de ses 4 archives d'ondes.
#[derive(Debug, Clone, Default)]
pub struct Bank {
    instruments: Vec<Instrument>,
    archives: [Option<Vec<Wave>>; 4],
}

impl Bank {
    /// Lit la banque n° `bank` de l'archive son et ses archives d'ondes.
    pub fn from_sdat(sdat: &[u8], archive: &SoundArchive, bank: u16) -> Result<Self, AudioError> {
        let format = |e: hadron_formats::FormatError| AudioError::Format(e.to_string());
        let info = archive.banks.get(bank as usize).and_then(Option::as_ref);
        let info = info.ok_or(AudioError::Format(format!("banque {bank} absente")))?;
        let file = |n: u16| {
            archive
                .file(sdat, n)
                .ok_or(AudioError::Format(format!("fichier {n} absent")))
        };
        let instruments = read_bank(file(info.info.file)?)
            .map_err(format)?
            .instruments;
        let mut archives: [Option<Vec<Wave>>; 4] = Default::default();
        for (slot, &swar) in info.info.wave_archives.iter().enumerate() {
            // 0xFFFF : case libre.
            let Some(entry) = archive
                .wave_archives
                .get(swar as usize)
                .and_then(Option::as_ref)
            else {
                continue;
            };
            let waves = read_wave_archive(file(entry.info.file)?).map_err(format)?;
            archives[slot] = Some(
                waves
                    .iter()
                    .enumerate()
                    .map(|(index, w)| Wave {
                        format: match w.format {
                            WaveFormat::Pcm8 => 0,
                            WaveFormat::Pcm16 => 1,
                            WaveFormat::Adpcm => 2,
                        },
                        looped: w.looped,
                        rate: w.rate,
                        timer: w.timer,
                        loop_start: w.loop_start,
                        length: w.loop_length,
                        archive: swar,
                        index: index as u16,
                    })
                    .collect(),
            );
        }
        Ok(Bank {
            instruments,
            archives,
        })
    }

    /// Le son que l'instrument `program` joue pour la note `key`, ou rien (programme absent,
    /// case vide, note hors de la batterie ou du clavier).
    pub fn sound(&self, program: u16, key: u8) -> Option<&Sound> {
        match self.instruments.get(program as usize)? {
            Instrument::Empty => None,
            Instrument::Single(sound) => Some(sound),
            Instrument::DrumSet { low, sounds } => {
                sounds.get(usize::from(key.checked_sub(*low)?))?.as_ref()
            }
            // La première zone dont la touche haute atteint la note.
            Instrument::KeySplit { zones } => {
                zones.iter().find(|(upper, _)| *upper >= key)?.1.as_ref()
            }
        }
    }

    /// L'onde d'un son d'échantillon (type 1), si son archive d'ondes est là.
    pub fn wave(&self, sound: &Sound) -> Option<&Wave> {
        let Source::Pcm { wave, archive } = sound.source else {
            return None;
        };
        self.archives
            .get(archive as usize)?
            .as_ref()?
            .get(wave as usize)
    }
}
