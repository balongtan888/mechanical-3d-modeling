# Security Policy

## Supported versions

| Version | Supported          |
| ------- | ------------------ |
| 0.1.x   | :white_check_mark: |

## Reporting a vulnerability

Mechanical 3D Modeling parses untrusted binary CAD files and JSON recipes. If you find
a crash, out-of-bounds panics, excessive memory use, or any other security
issue (including denial-of-service via crafted files), please report it
privately via GitHub Security Advisories ("Report a vulnerability" in the
Security tab of the repository) rather than opening a public issue.

Please include:

- the `mechanical3d version`
- the command or MCP request used
- a minimal reproducer file if possible (`mechanical3d inspect <file> --json`)
- a description of the impact

We will acknowledge reports within 7 days and aim to publish a fix within
30 days.

## Scope notes

- `mechanical3d` runs locally and reads files you point it at; it does not open
  network connections except in scripts you choose to run (`install.sh` /
  `install.ps1` download release archives from GitHub).
- Resource limits are imposed by the underlying `cadmpeg` codec stack
  (`ResourceLimits::desktop()`) and by the JSON line size handled by the MCP
  server; very large inputs may fail cleanly rather than exhaust memory.
- Recipe JSON is validated before any kernel operation (positive dimensions,
  non-zero axes, valid edge indices).
