#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod onenote;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod worker;

fn main() {
    #[cfg(windows)]
    app::run();
    #[cfg(not(windows))]
    eprintln!("The cat lives on the Windows desktop. Build it with ./build.sh, or look at it with: cargo run --example preview");
}
