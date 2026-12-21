//! Aubelande : jeu d'exploration, de survie et de construction sur Aube Engine.
//!
//! Lancement : `cargo run --release -p aube-game`.

mod app;
mod crafting;
mod gameplay;
mod inventory;
mod player;
mod ui;

use std::path::PathBuf;

use aube_engine::core::config::CONFIG_FILE_NAME;
use winit::event_loop::EventLoop;

use crate::app::{GameApp, StartupOptions};

const HELP: &str = "\
Aubelande — jeu voxel sur Aube Engine

UTILISATION :
    aubelande [OPTIONS]

OPTIONS :
    --world <nom>        Démarre directement dans le monde <nom> (charge la sauvegarde
                         existante ou en crée un nouveau avec ce nom)
    --seed <nombre>      Graine du nouveau monde créé via --world
    --saves-dir <chemin> Dossier des sauvegardes (défaut : saves)
    --config <chemin>    Fichier de configuration TOML (défaut : aube_config.toml)
    -h, --help           Affiche cette aide
    -V, --version        Affiche la version

COMMANDES EN JEU :
    ZQSD / WASD          Se déplacer
    Souris / Molette     Caméra / zoom
    Maj                  Courir
    Espace               Sauter
    Clic gauche          Casser un bloc (maintenir) / attaquer une créature
    Clic droit           Poser l'objet sélectionné
    1 à 9                Choisir une case de la barre rapide
    E                    Inventaire et artisanat
    Échap                Pause
    F11                  Plein écran";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let mut config_path = PathBuf::from(CONFIG_FILE_NAME);
    let mut saves_dir = PathBuf::from("saves");
    let mut world: Option<String> = None;
    let mut seed: Option<u64> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("aubelande {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--world" => {
                let Some(value) = args.next() else {
                    eprintln!("--world attend un nom de monde.\n\n{HELP}");
                    std::process::exit(2);
                };
                world = Some(value);
            }
            "--seed" => {
                let Some(value) = args.next() else {
                    eprintln!("--seed attend un nombre entier.\n\n{HELP}");
                    std::process::exit(2);
                };
                match value.parse::<u64>() {
                    Ok(number) => seed = Some(number),
                    Err(_) => {
                        eprintln!("Graine invalide : « {value} » (nombre entier attendu).");
                        std::process::exit(2);
                    }
                }
            }
            "--saves-dir" => {
                let Some(value) = args.next() else {
                    eprintln!("--saves-dir attend un chemin.\n\n{HELP}");
                    std::process::exit(2);
                };
                saves_dir = PathBuf::from(value);
            }
            "--config" => {
                let Some(value) = args.next() else {
                    eprintln!("--config attend un chemin.\n\n{HELP}");
                    std::process::exit(2);
                };
                config_path = PathBuf::from(value);
            }
            other => {
                eprintln!("Option inconnue : « {other} ».\n\n{HELP}");
                std::process::exit(2);
            }
        }
    }

    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Poll);
    let mut app = GameApp::new(StartupOptions {
        config_path,
        saves_dir,
        auto_world: world,
        auto_seed: seed,
    });
    event_loop.run_app(&mut app)?;
    Ok(())
}
