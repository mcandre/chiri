# chiri: crossplatform package generator

[![man page](https://badgen.net/static/man/page/yellow?icon=readthedocs)](https://mcandre.github.io/chiri/mandoc/chiri.html) [![Crate Downloads](https://badgen.net/crates/d/chiri?label=crate+downloads&icon=rust)](https://crates.io/crates/chiri) [![API Docs](https://badgen.net/static/docs/API/3eca2a?icon=docs.rs)](https://docs.rs/chiri/latest/chiri/) [![License](https://badgen.net/static/license/BSD/ab2b29?icon=freebsd)](LICENSE.md) [![AI](https://badgen.net/static/ai/Gemini|hint?color=886fbf&icon=google-gemini)](AI-DECLARATION.md) [![Donate](https://badgen.net/static/sponsor/%E2%99%A5?color=bf3988&icon=github)](https://github.com/sponsors/mcandre)

![sakura bloom](https://raw.githubusercontent.com/mcandre/chiri/main/chiri.webp)

# ABOUT

chiri builds installers for a wide variety of platforms.

Through chiri, we encourage more developers to publish crossplatform applications.

Scatter packages like so many leaves on the wind.

# DOWNLOAD

```sh
cargo install chiri
```

## Prerequisites

* [cargo](https://doc.rust-lang.org/cargo/)

## Postinstall

Register `~/.cargo/bin` to `PATH` environment variable.

For details on building from source, see [DEVELOPMENT](DEVELOPMENT.md).

# TIPS

Fully static [Go](https://go.dev/)/[musl](https://musl.libc.org/) binaries tend to improve portability for compiled applications.

Windows Installer does not integrate well with UNIX file paths. For example, copy Windows packages from WSL to NTFS, before attempting to test them.

# RESOURCES

Prior art, personal plugs, and tools for developing portable applications (including non-Rust projects)!

* [alien](https://joeyh.name/code/alien/) - an OS package converter
* [apple-platform-rs](https://github.com/indygreg/apple-platform-rs), [bomutils](https://github.com/hogliux/bomutils), [stuckliste](https://github.com/igankevich/stuckliste) - Apple Bom format research
* [bedrock](https://bedrocklinux.org/) - a metapackage manager
* [cargo](https://doc.rust-lang.org/cargo/) - a crossplatform package manager for Rust projects
* [Docker](https://www.docker.com/) - a package manager for containers
* [emerge](https://wiki.gentoo.org/wiki/Basic_guide_to_write_Gentoo_Ebuilds) - source based packages for Gentoo
* [flatpak](https://flatpak.org/) - a package manager for Linux
* [fpm](https://github.com/jordansissel/fpm) - an older, host native package generator
* [go mod](https://go.dev/doc/modules/gomod-ref) - a crossplatform package manager for Go applications
* [goreleaser](https://goreleaser.com/) - a crossplatform binary & package generator
* [Homebrew](https://brew.sh/) - a package manager for Linux and macOS
* [mcandre/crit](https://github.com/mcandre/crit) - an automated Rust multiplatform compiler
* [mcandre/curlgen](https://mcandre.github.io/curlgen/) - a curl install command generator
* [mcandre/tuco](https://github.com/mcandre/tuco) - an automated Go multiplatform compiler
* [msitools](https://gitlab.gnome.org/GNOME/msitools) - a Linux framework for generating Windows MSI packages
* [pkgs.org](https://pkgs.org/) - crossplatform package repository
* [pkgsrc](https://www.netbsd.org/docs/pkgsrc/developers-guide.html) - source based packages for NetBSD family
* [tree](https://en.wikipedia.org/wiki/Tree_(command)) - recursive directory browser
* [UTM](https://mac.getutm.app/) - a macOS emulator with support for NetBSD and other operating systems
* [xgo](https://github.com/techknowlogick/xgo) - an automated cGo multiplatform compiler

🌸
