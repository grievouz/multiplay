//! multiplay for the Mac: many YouTube videos at once, mixed by us.

mod deck;
mod library;
mod mixer;
mod resolve;
mod tools;
mod track;
mod ui;
mod updater;

fn main() {
    ui::run();
}
