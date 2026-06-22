#[cfg(not(target_os = "macos"))]
mod glommio_examples;

fn main() {
    #[cfg(not(target_os = "macos"))]
    glommio_examples::run();
}
