fn main() {
    let code = match ake::record_and_admin_commands::run() {
        Ok(code) => code,
        Err(error) => {
            let trace = ake::trace_id::current_or_new();
            ake::response_envelope::write_failure(&error, &trace, true);
            error.code.exit_code()
        }
    };
    std::process::exit(code);
}
