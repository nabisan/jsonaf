# Lexer per-token cost

- STATUS: OPEN
- PRIORITY: 50

Skip of a flat number array costs about 1.6x serde_json on the M4 (1.9 vs
1.26 us for 112 numbers); a hand loop over the same bytes takes 0.79 us.
Profile on Linux with perf before changing the state machine.
