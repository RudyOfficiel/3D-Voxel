//! Astralith : jeu d'exploration, de survie et de construction sur Aube Engine.
//!
//! Lancement : `cargo run --release -p aube-game`.

// Pas de fenêtre de console dans l'exécutable de release Windows (double-clic) ; en debug, la
// console reste disponible pour les journaux.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

mod app;
mod audio;
mod chests;
mod crafting;
mod gameplay;
mod inventory;
mod player;
mod progression;
mod survival;
mod ui;

use std::path::PathBuf;

use aube_engine::core::config::CONFIG_FILE_NAME;
use winit::event_loop::EventLoop;

use crate::app::{GameApp, StartupOptions};

const HELP: &str = "\
Astralith — jeu voxel sur Aube Engine

UTILISATION :
    astralith [OPTIONS]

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
    Clic droit           Poser un bloc, ouvrir un coffre, manger, nourrir un Sylvain ou le tondre
    1 à 9                Choisir une case de la barre rapide
    E                    Inventaire et artisanat
    F5                   Changer de caméra (troisième personne, première personne, caméra inversée)
    Échap                Pause
    F11                  Plein écran";

/// Rattache le processus au terminal parent (cmd, PowerShell) sous Windows.
///
/// L'exécutable de release est compilé sans console : ce rattachement permet à `--help`,
/// `--version` et aux erreurs d'arguments de s'afficher quand le jeu est lancé depuis un
/// terminal. Un double-clic n'a pas de console parente : l'appel échoue sans créer de fenêtre.
#[cfg(all(windows, not(debug_assertions)))]
fn attach_parent_console() {
    unsafe extern "system" {
        fn AttachConsole(process_id: u32) -> i32;
    }
    // ATTACH_PARENT_PROCESS = -1.
    unsafe {
        AttachConsole(u32::MAX);
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn attach_parent_console() {}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    attach_parent_console();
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
                println!("astralith {}", env!("CARGO_PKG_VERSION"));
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
