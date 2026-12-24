CLANG ?= clang
GZIP ?= gzip
SOURCES := $(addprefix compiler/,$(shell tr '\n' ' ' < compiler/sources.txt))
SEED_IR := bootstrap/brief.ll.gz
SEED := build/brief-seed
BRIEF := build/brief
STAGE2 := build/brief-stage2
TEST_RUNNER := build/brief-test
INPUTS := compiler/sources.txt $(SOURCES) $(wildcard std/*.brf std/*/*.brf)
ENV := BRIEF_STD="$(abspath std)" CLANG="$(CLANG)"

.PHONY: all seed build stage1 release small static stage2 test check update-seed clean
.DELETE_ON_ERROR:

all: build

seed: $(SEED)

$(SEED): $(SEED_IR)
	mkdir -p build
	$(GZIP) -dc $< | $(CLANG) -x ir -O0 -Wno-override-module - -o $@

build stage1: $(BRIEF)

$(BRIEF): $(SEED) $(INPUTS)
	$(ENV) $(SEED) $(SOURCES) -o $@

release: $(BRIEF)
	$(ENV) $(BRIEF) $(SOURCES) --release -o $(BRIEF).tmp
	mv -f $(BRIEF).tmp $(BRIEF)

small: $(BRIEF)
	$(ENV) $(BRIEF) $(SOURCES) --small -o $(BRIEF).tmp
	mv -f $(BRIEF).tmp $(BRIEF)

static: $(BRIEF)
	$(ENV) $(BRIEF) $(SOURCES) --static -o $(BRIEF).tmp
	mv -f $(BRIEF).tmp $(BRIEF)

$(STAGE2): $(BRIEF) $(INPUTS)
	$(ENV) $(BRIEF) $(SOURCES) -o $@

stage2: $(STAGE2)
	$(ENV) $(BRIEF) $(SOURCES) --emit-llvm -o build/stage1.ll
	$(ENV) $(STAGE2) $(SOURCES) --emit-llvm -o build/stage2.ll
	cmp -s build/stage1.ll build/stage2.ll
	rm build/stage1.ll build/stage2.ll

$(TEST_RUNNER): tests/runner.brf $(BRIEF)
	$(ENV) $(BRIEF) $< -o $@

export FILTER
test: build $(TEST_RUNNER)
	$(ENV) $(TEST_RUNNER) $(BRIEF) "$$FILTER"

check: stage2 test

update-seed: stage2
	$(ENV) $(STAGE2) $(SOURCES) --emit-llvm -o build/brief.ll
	$(GZIP) -n -9 -c build/brief.ll > $(SEED_IR).tmp
	mv $(SEED_IR).tmp $(SEED_IR)
	rm build/brief.ll

clean:
	rm -rf build
