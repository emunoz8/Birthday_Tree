mod tree;
mod ui;

use eframe::egui;
use ui::BirthdayTreeApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Birthday Binary Search Tree")
            .with_inner_size([1100.0, 750.0])
            .with_min_inner_size([750.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Birthday Binary Search Tree",
        options,
        Box::new(|_creation_context| Ok(Box::new(BirthdayTreeApp::default()))),
    )
}
