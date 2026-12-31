//! The conversation with OpenRecord.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

use openrecord_plugin_kit::protocol::{is_text, Call, MAX_TEXT_CHARS};
use openrecord_plugin_kit::sdk::{Event, PluginSession, SdkError};

use crate::filter::{Filter, Notice};
use crate::model::{ModelSource, NoModel, OWN_LICENSE};
use crate::settings::{Looked, Settings, SettingsFile};

/// The same as in `plugin.json`: OpenRecord checks.
pub const PLUGIN_ID: &str = "studio.openrecord.background-ai";
pub const PLUGIN_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Who made the model and under which license, written in the data folder.
pub const LICENSE_FILE: &str = "MODEL-LICENSE.txt";

/// Filter what OpenRecord hands over until it says to stop. The settings are
/// in `folder`.
pub fn serve<R: Read, W: Write>(
    input: R,
    output: W,
    folder: &Path,
    model: Arc<dyn ModelSource>,
) -> Result<(), SdkError> {
    let mut session = PluginSession::connect(input, output, PLUGIN_ID, PLUGIN_VERSION)?;
    let mut file = SettingsFile::of(folder);
    // The license of the model goes with it. Without a right to write there,
    // it is in the repository.
    let license = folder.join(LICENSE_FILE);
    if !license.exists() {
        let _ = std::fs::write(license, OWN_LICENSE);
    }
    let mut filter = Filter::new(folder, model, Settings::default());
    let mut told = BTreeSet::new();
    look(&mut file, &mut filter, &mut session, &mut told)?;
    loop {
        match session.next_event()? {
            Event::Filter(mut picture) => {
                let size = (picture.width as usize, picture.height as usize);
                filter.filter(picture.instance, picture.time_us, size, &mut picture.rgba);
                session.filtered(picture)?;
                for notice in filter.notices() {
                    tell(&mut session, &mut told, words(&notice))?;
                }
            }
            Event::FilterEnd(source) => filter.end(source),
            Event::Tick(_) => {
                look(&mut file, &mut filter, &mut session, &mut told)?;
                filter.look();
            }
            Event::Shutdown | Event::Closed => return Ok(()),
            _ => {}
        }
    }
}

/// Take the settings in when their file changed.
fn look<R: Read, W: Write>(
    file: &mut SettingsFile,
    filter: &mut Filter,
    session: &mut PluginSession<R, W>,
    told: &mut BTreeSet<String>,
) -> Result<(), SdkError> {
    match file.look() {
        Looked::Same => Ok(()),
        Looked::Changed(settings, wrong) => {
            filter.set(*settings);
            if wrong.is_empty() {
                return Ok(());
            }
            let keys = wrong.join(", ");
            tell(
                session,
                told,
                format!("settings.json: value not taken / valeur refusée : {keys}"),
            )
        }
        Looked::Unreadable => tell(
            session,
            told,
            "settings.json cannot be read: the settings stay as they were. / \
             settings.json est illisible : les réglages restent les mêmes."
                .into(),
        ),
    }
}

/// Tell the user, once for each text while the plugin runs.
fn tell<R: Read, W: Write>(
    session: &mut PluginSession<R, W>,
    told: &mut BTreeSet<String>,
    text: String,
) -> Result<(), SdkError> {
    // Longer or with a line feed, OpenRecord would refuse it.
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TEXT_CHARS)
        .collect();
    if !is_text(&text) || !told.insert(text.clone()) {
        return Ok(());
    }
    if session.holds("notify") {
        // Refused, it is not worth stopping for.
        session.request(Call::Notify { text })?;
        Ok(())
    } else {
        session.log(&text)
    }
}

/// In English then in French: a plugin is not told the user's language.
fn words(notice: &Notice) -> String {
    match notice {
        Notice::NoModel(NoModel::Missing(file)) => format!(
            "The plugin's data folder holds a model without {file}. The background is left as \
             it is. / Le dossier de données de l'extension contient un modèle sans {file}. \
             L'arrière-plan reste tel quel."
        ),
        Notice::NoModel(NoModel::Unusable(why)) => format!(
            "The model cannot be used: the background is left as it is. / Le modèle est \
             inutilisable : l'arrière-plan reste tel quel. ({why})"
        ),
        Notice::NoPicture => "No background picture is set: the color is shown. / Aucune image \
             d'arrière-plan n'est réglée : la couleur est affichée."
            .into(),
        Notice::BadPicture(why) => format!(
            "The background picture cannot be read: the color is shown. / L'image \
             d'arrière-plan est illisible : la couleur est affichée. ({why})"
        ),
    }
}
