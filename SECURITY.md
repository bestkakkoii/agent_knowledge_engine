# Security

Report vulnerabilities through GitHub private security advisories for this
repository. Do not open a public issue that contains exploit detail.

The engine is local-first. It does not transmit knowledge. Project isolation
is a logical check in the reader, not a defense against another process that
opens `store.redb` directly. Treat the data directory as private to the user
account.
