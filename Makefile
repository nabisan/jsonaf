SUMMARY = target/deribit_summary.json

check:
	cargo fmt --check
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace
	RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

bench: $(SUMMARY)
	cargo bench -p jsonaf --bench jsonaf -- $(CURDIR)/$(SUMMARY)

$(SUMMARY):
	mkdir -p target
	curl -sSf -o $@ 'https://test.deribit.com/api/v2/public/get_book_summary_by_currency?currency=BTC&kind=option'

golden:
	JSONAF_GOLDEN=1 cargo test -p jsonaf --test golden
	node jsonaf/tests/golden/stringify.js

.PHONY: check bench golden
