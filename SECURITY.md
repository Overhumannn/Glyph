# Reporting a security issue

Use **Security → Report a vulnerability** if GitHub private vulnerability reporting is available. Include the affected version, platform, impact, and safe steps using synthetic data. If private reporting is unavailable, ask a maintainer to open a private reporting channel before sharing sensitive details.

Glyph pins dependencies in Cargo.lock. CI runs RustSec, cargo-deny, and an explicit review of known maintenance warnings. [Security report](docs/engineering/security-report.md)
