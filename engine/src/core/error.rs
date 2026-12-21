//! Type d'erreur commun au moteur.

use thiserror::Error;

/// Erreurs pouvant survenir dans le moteur.
#[derive(Debug, Error)]
pub enum EngineError {
    #[error("erreur d'entrée/sortie : {0}")]
    Io(#[from] std::io::Error),

    #[error("erreur de configuration : {0}")]
    Config(String),

    #[error("erreur de rendu : {0}")]
    Render(String),

    #[error("erreur de sauvegarde : {0}")]
    Save(#[from] crate::save::SaveError),
}

/// Résultat pratique utilisé dans tout le moteur.
pub type Result<T> = std::result::Result<T, EngineError>;
