fn main() {
    let code = match ake::cli::run() {
        Ok(code) => code,
        Err(error) => {
            let envelope = error.envelope("00000000000000000000000000000000");
            let mut out = std::io::stdout().lock();
            use std::io::Write;
            let _ = out.write_all(envelope.canonical().as_bytes());
            let _ = out.write_all(b"\n");
            error.code.exit_code()
        }
    };
    std::process::exit(code);
}
