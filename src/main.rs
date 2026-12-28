fn main() {
    let code = match ake::record_and_admin_commands::run() {
        Ok(code) => code,
        Err(error) => {
            let trace = ake::crypto::current_or_new();
            ake::error::write_failure(&error, &trace, true);
            error.code.exit_code()
        }
    };
    std::process::exit(code);
}
