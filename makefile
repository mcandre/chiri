.POSIX:
.SILENT:
.PHONY: \
	all \
	audit \
	build \
	cargo-check \
	chiri \
	clean \
	clean-cargo \
	clean-chiri
	clean-chroot \
	clean-examples \
	clean-go \
	clean-package \
	clean-rust \
	clean-shell \
	clippy \
	doc \
	docker-build \
	docker-export \
	docker-export-amd64 \
	docker-export-arm64 \
	docker-export-riscv64 \
	docker-push \
	docker-test \
	install \
	itest \
	itest-go \
	itest-rust \
	itest-shell \
	lint \
	package \
	publish \
	rustfmt \
	test \
	uninstall \
	upload \
	upload-packages
.IGNORE: \
	clean \
	clean-cargo \
	clean-example

VERSION!=cargo metadata --format-version 1 --no-deps | jq -r ".packages[0].version"

all: build

audit: cargo-audit

build:
	cargo build --release

cargo-audit:
	cargo audit

cargo-check:
	cargo check

chiri: docker-export
	chiri

clean: clean-cargo clean-chiri clean-chroot clean-examples

clean-cargo:
	cargo clean

clean-chiri:
	chiri -c

clean-chroot:
	./docker-export -c

clean-examples: clean-go clean-shell

clean-go:
	sh -c "cd examples/go && chiri -c"

clean-package: clean-chiri clean-chroot

clean-rust:
	sh -c "cd examples/rust && chiri -c"

clean-shell:
	sh -c "cd examples/shell && chiri -c"

clippy:
	cargo clippy

doc:
	cargo doc

docker-build:
	docker buildx bake all --var "VERSION=$(VERSION)"

docker-export: \
	docker-export-amd64 \
	docker-export-arm64 \
	docker-export-riscv64

docker-export-amd64: docker-test
	./docker-export -p linux/amd64

docker-export-arm64: docker-test
	./docker-export -p linux/arm64

docker-export-riscv64: docker-test
	./docker-export -p linux/riscv64

docker-push:
	docker buildx bake production --var "VERSION=$(VERSION)" --push

docker-test:
	docker buildx bake test --var "VERSION=$(VERSION)" --push

install:
	cargo install --force --path .

itest: itest-go itest-rust itest-shell

itest-go:
	sh -c "cd examples/go && chiri && tree .chiri/artifacts"

itest-rust:
	sh -c "cd examples/rust && chiri && tree .chiri/artifacts"

itest-shell:
	sh -c "cd examples/shell && chiri && tree .chiri/artifacts"

lint: \
	cargo-check \
	clippy \
	doc \
	rustfmt

package: chiri docker-test

publish:
	cargo publish

rustfmt:
	cargo fmt

test:
	cargo test

uninstall:
	cargo uninstall chiri

upload: docker-push upload-packages

upload-packages:
	./upload
