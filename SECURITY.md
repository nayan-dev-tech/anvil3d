# Security Policy

## Reporting a Vulnerability

Please report security vulnerabilities privately via GitHub Security Advisories on the repository rather than opening a public issue.

## Design Defaults

- No arbitrary Python or shell execution inside the app or MCP server.
- Native MCP (`--mcp`) uses stdio by default; live GUI attach listens only on loopback (`127.0.0.1`) with a per-session random token.
- File parsers and MCP handlers must never panic on untrusted input and must validate bounds before allocating memory.
- Remote asset library API tokens are opt-in only and never bundled in source control.
