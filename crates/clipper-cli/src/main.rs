fn main() {
    if let Err(err) = clipper_core::init() {
        eprintln!("error: {err}");
        std::process::exit(1);
    }
    println!("clipper-cli: FFmpeg initialized");
}
