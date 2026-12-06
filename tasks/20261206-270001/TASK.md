# Lexer, tree, printers, derive

- STATUS: CLOSED
- PRIORITY: 90
- TAGS: release

0.1.0. JSONTestSuite: all 95 y_ accepted with mach and hum round trips, all
188 n_ rejected, the 35 i_ verdicts in tests/transcript.rs. Human output and
3019 floats equal node JSON.stringify (tests/golden). Real Deribit and Binance
payloads decode into typed structs in tests/transcript.rs. Depth 1e6 parses,
prints and drops.
