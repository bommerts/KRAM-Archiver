# Linux x86-64. Let Cargo track both Rust and native library changes.
PREFIX ?= /usr
DESTDIR ?=
TARGET_DIR := target
.PHONY: all kram clean install test deb
all: kram

kram:
	# Release panics abort. Omit Rust stack unwinding tables only on the packaged CLI.
	cargo rustc --profile linux-release --bin kram --locked --target-dir "$(TARGET_DIR)" -- -Cforce-unwind-tables=no
	install -m755 "$(TARGET_DIR)/linux-release/kram" kram

install: kram
	install -Dm755 kram "$(DESTDIR)$(PREFIX)/bin/kram"
	install -Dm644 packaging/deb/kram.1 "$(DESTDIR)$(PREFIX)/share/man/man1/kram.1"
	install -Dm644 packaging/deb/kram-archiver.xml "$(DESTDIR)$(PREFIX)/share/mime/packages/kram-archiver.xml"
	install -Dm644 README.md "$(DESTDIR)$(PREFIX)/share/doc/kram-archiver/README.md"

test: kram
	cargo test --locked --bin kram
	@set -e; \
	TMP=$$(mktemp -d); \
	trap 'rm -rf "$$TMP"' EXIT; \
	mkdir -p "$$TMP/src/sub"; \
	printf 'Hello KRAM archiver on Linux!\n%.0s' $$(seq 1 200) > "$$TMP/src/prose.txt"; \
	printf '{"id":1,"name":"alpha","v":100}\n{"id":2,"name":"beta","v":101}\n' > "$$TMP/src/sub/data.ndjson"; \
	./kram --version; \
	for ext in kram krm zip rar arj; do \
		./kram pack "$$TMP/src" "$$TMP/test.$$ext" --mode balanced; \
		./kram verify "$$TMP/test.$$ext"; \
		./kram info "$$TMP/test.$$ext" > /dev/null; \
		mkdir -p "$$TMP/out_$$ext"; \
		./kram unpack "$$TMP/test.$$ext" "$$TMP/out_$$ext"; \
		diff -r "$$TMP/src" "$$TMP/out_$$ext"; \
	done; \
	./kram convert "$$TMP/test.zip" "$$TMP/converted.kram" --mode max; \
	./kram verify "$$TMP/converted.kram"; \
	echo "ALL LINUX FORMAT TESTS PASSED!"

deb:
	bash packaging/deb/build_deb.sh

clean:
	cargo clean --target-dir "$(TARGET_DIR)"
	rm -f kram
