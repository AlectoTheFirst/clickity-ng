//! Clickity: keyboard sounds from Mechvibes sound pack zips.

mod audio;
mod keys;
mod pack;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(test)]
mod tests;

fn main() {
    #[cfg(target_os = "linux")]
    linux::run();
    #[cfg(target_os = "macos")]
    macos::run();
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        eprintln!("error: Clickity runs only on macOS and Linux");
        std::process::exit(1);
    }
}
