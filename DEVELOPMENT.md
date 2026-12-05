# DEVELOPMENT

We follow standard, `cargo` based operations for compiling and unit testing Rust code.

For advanced operations, such as linting, we further supplement with some software industry tools.

# PREREQUISITES

* a UNIX-like environment (e.g. [WSL](https://learn.microsoft.com/en-us/windows/wsl/))
* [bash](https://www.gnu.org/software/bash/) 3+
* [Docker](https://www.docker.com/)
* [gh](https://cli.github.com/)
* [jq](https://jqlang.org/)
* [make](https://pubs.opengroup.org/onlinepubs/9799919799/utilities/make.html)
* [Rust](https://www.rust-lang.org/en-US/)
* GNU/BSD [tar](https://en.wikipedia.org/wiki/Tar_(computing))
* Provision additional dev tools with `make -f install.mk`

For details on provisioning C/C++ components, see [NATIVE](NATIVE.md).

## Recommended

* [asdf](https://asdf-vm.com/)

## Postinstall

Register `~/.cargo/bin` to `PATH` environment variable.

# TASKS

We automate engineering tasks.

## Build

```sh
make
```

## Install

```sh
make install
```

## Uninstall

```sh
make uninstall
```

## Security Audit

```sh
make audit
```

## Lint

```sh
make lint
```

## Unit Test

```sh
make test
```

## Integration Test

```sh
make itest
```

## Publish Crate

```sh
make publish
```

## Package

```sh
make package
```

## Upload Packages

```sh
make upload
```

## Clean Workspace

```sh
make clean
```
