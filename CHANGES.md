## Release v0.1.0

- Initial release: pull `Lexer` over `&str` with strict RFC 8259 grammar,
  `Json` tree keeping number text, key order and duplicates, machine and
  human printing (`JSON.stringify` layout, JS float format),
  `OfJson` / `JsonOf` for std types and `Fixed<D>`, and
  `#[derive(OfJson, JsonOf)]` with `rename`, `default`, `option`, `string`,
  `allow_extra_fields` and `tag`. Errors carry line, column, offset and
  field path. Iterative parse, print and drop.
