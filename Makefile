CARGO ?= cargo
MANIFEST := bootstrap/Cargo.toml
STAGE1_SOURCES := $(addprefix compiler/,$(shell tr '\n' ' ' < compiler/sources.txt))
STAGE1 := build/brief-stage1

.PHONY: all stage0 stage1 release bootstrap-test test check bench clean

all: stage1

stage0:
	$(CARGO) build --locked --manifest-path $(MANIFEST)

stage1:
	mkdir -p build
	$(CARGO) run --locked --manifest-path $(MANIFEST) -- $(STAGE1_SOURCES) -o $(STAGE1)

release:
	$(CARGO) build --release --locked --manifest-path $(MANIFEST)

bootstrap-test:
	$(CARGO) test --locked --manifest-path $(MANIFEST) --test e2e bootstrap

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
	rm -f $(STAGE1)
