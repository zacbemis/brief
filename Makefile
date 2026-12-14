CARGO ?= cargo
MANIFEST := bootstrap/Cargo.toml

.PHONY: all stage0 release test check bench clean

all: stage0

stage0:
	$(CARGO) build --locked --manifest-path $(MANIFEST)

release:
	$(CARGO) build --release --locked --manifest-path $(MANIFEST)

test:
	$(CARGO) test --locked --manifest-path $(MANIFEST)

check:
	$(CARGO) fmt --manifest-path $(MANIFEST) -- --check
	$(CARGO) check --locked --manifest-path $(MANIFEST) --all-targets
	$(CARGO) clippy --locked --manifest-path $(MANIFEST) --all-targets -- -D warnings

bench:
	$(CARGO) bench --locked --manifest-path $(MANIFEST)

clean:
	$(CARGO) clean --manifest-path $(MANIFEST)
