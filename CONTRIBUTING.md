# Contributing

Run `cargo test` before opening a pull request.

Do not add a retrieval backend, model client, or telemetry sink without a
measured gap in the current exact or lexical path. Do not commit database
files, credentials, or machine-specific paths.

The store format is schema version 1. A breaking change needs an explicit
migration and a schema bump.
