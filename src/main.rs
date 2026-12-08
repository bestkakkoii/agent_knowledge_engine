fn main() {
    let code = match ake::cli::run() {
        Ok(code) => code,
        Err(error) => {
            let trace = ake::crypto::current_trace();
            let trace = if ake::crypto::valid_trace(&trace) {
                trace
            } else {
                "00000000000000000000000000000000".to_string()
            };
            ake::error::write_failure(&error, &trace, true);
            error.code.exit_code()
        }
    };
    std::process::exit(code);
}
