//! The program OpenRecord starts, in the plugin's data folder.

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use background_ai::model::ModelFolder;
use background_ai::serve::serve;
use openrecord_plugin_kit::sdk::SdkError;

fn main() -> ExitCode {
    let folder = PathBuf::from(".");
    let model = Arc::new(ModelFolder::new(folder.clone()));
    match serve(io::stdin().lock(), io::stdout().lock(), &folder, model) {
        Ok(()) | Err(SdkError::Shutdown) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
