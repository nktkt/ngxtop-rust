fn main() {
    if let Err(error) = ngxtop::run() {
        eprintln!("Error: {error}");
        std::process::exit(1);
    }
}
