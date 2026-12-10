//! VMP entry point: parses command-line options, loads the saved configuration
//! and hands control to the egui/eframe application shell.

use std::path::PathBuf;

use eframe::egui;
use vmp::app::{AppArgs, VmpApp};
use vmp::config::{AppPaths, Config};
use vmp::theme;

const APP_NAME: &str = "VMP";

struct VmpShell {
    app: VmpApp,
}

impl eframe::App for VmpShell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.app.tick(&ctx);
        self.app.ui_root(ui);
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.app
            .palette()
            .window_bg
            .to_normalized_gamma_f32()
    }

    fn on_exit(&mut self) {
        self.app.save_now();
    }
}

fn parse_args() -> AppArgs {
    let mut args = AppArgs::default();
    let mut iter = std::env::args().skip(1);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--demo" => args.demo = true,
            "--compact" => args.compact = true,
            "--skins" => args.skins = true,
            "--play" | "-p" => {
                args.play = iter.next().map(PathBuf::from);
            }
            "--help" | "-h" => {
                print_help();
                std::process::exit(0);
            }
            "--version" | "-V" => {
                println!("{APP_NAME} {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            other if !other.starts_with('-') => {
                args.play = Some(PathBuf::from(other));
            }
            other => {
                eprintln!("vmp: ignoring unknown option {other}");
            }
        }
    }
    args
}

fn print_help() {
    println!(
        "{APP_NAME} {} — a clean-room, Windows Media Player inspired player\n\
         \n\
         USAGE:\n    vmp [OPTIONS] [FILE]\n\
         \n\
         OPTIONS:\n\
         \x20   -p, --play <FILE>   Start playback with FILE\n\
         \x20       --compact       Start in the compact player layout\n\
         \x20       --skins         Open the skin browser on launch\n\
         \x20       --demo          Open a populated demo layout\n\
         \x20   -h, --help          Print this help\n\
         \x20   -V, --version       Print the version",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() -> eframe::Result {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info"),
    )
    .init();

    let args = parse_args();
    let paths = AppPaths::resolve();
    if let Err(err) = paths.ensure() {
        eprintln!("vmp: could not create application directories: {err}");
    }

    // Read the configuration once so the window can be created at the saved
    // size. VmpApp::new loads its own copy for the live application state.
    let config = Config::load(&paths);
    let (size, min_size, resizable) = if args.compact {
        (
            egui::vec2(config.compact_size[0], config.compact_size[1]),
            egui::vec2(256.0, 130.0),
            false,
        )
    } else {
        (
            egui::vec2(config.window_size[0].max(900.0), config.window_size[1].max(560.0)),
            egui::vec2(900.0, 560.0),
            true,
        )
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            .with_app_id("vmp")
            .with_inner_size(size)
            .with_min_inner_size(min_size)
            .with_decorations(false)
            .with_resizable(resizable),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            theme::install_fonts(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx, config.theme);
            let app = VmpApp::new(&cc.egui_ctx, paths, args);
            Ok(Box::new(VmpShell { app }))
        }),
    )
}
