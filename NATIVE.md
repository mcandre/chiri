# NATIVE DEPENDENCIES

Some Rust dependencies rely on native C/C++ resources.

# RUNTIME

* [acl](https://savannah.nongnu.org/git/?group=acl)
* [BLAKE2](https://github.com/BLAKE2/libb2)
* [bzip2](https://sourceware.org/bzip2/)
* [lz4](https://lz4.org/)
* [xz](https://tukaani.org/xz/)
* [zlib](https://zlib.net/)
* [zstd](https://meta.github.io/zstd/)

## Alpine Linux

```sh
sudo apk add -U \
    acl \
    bzip2 \
    libb2 \
    lz4 \
    xz \
    zlib \
    zstd
```

## Debian

```sh
sudo apt-get update && \
sudo apt-get install -y \
    libacl1 \
    libb2-1 \
    libbz2-1.0 \
    liblz4-1 \
    liblzma5 \
    libzstd1 \
    zlib1g
```

## FreeBSD

```sh
sudo pkg install -y \
    libb2 \
    libtool \
    liblz4
```

## macOS (Homebrew)

```sh
xcode-select --install
brew install -y \
    bzip2 \
    libb2 \
    lz4 \
    xz \
    zlib \
    zstd
```

## RHEL

```sh
sudo dnf install -y \
    bzip2-libs \
    libacl \
    libb2 \
    libzstd \
    lz4 \
    xz \
    zlib
```

# BUILDTIME

* Runtime libraries + Headers
* C/C++ Toolchain (Xcode, `@development-tools`, `build-essential`, etc.)
* clang
* cmake

## Alpine Linux

```sh
sudo apk add -U \
    acl-dev \
    build-base \
    bzip2-dev \
    clang \
    cmake \
    libb2-dev \
    lz4-dev \
    xz-dev \
    zlib-dev \
    zstd-dev
```

## Debian

```sh
sudo apt-get update
sudo apt-get install -y \
    build-essential \
    clang \
    cmake \
    libacl1-dev \
    libb2-dev \
    libbz2-dev \
    liblz4-dev \
    liblzma-dev \
    libzstd-dev \
    zlib1g-dev
```

## FreeBSD

```sh
sudo pkg install -y \
    autoconf \
    automake \
    cmake \
    libb2 \
    libtool \
    liblz4 \
    gmake
```

## macOS (Homebrew)

```sh
xcode-select --install
brew install -y \
    bzip2 \
    cmake \
    libb2 \
    lz4 \
    xz \
    zlib \
    zstd
```

## RHEL

```sh
sudo dnf install -y \
    @development-tools \
    clang \
    cmake \
    libacl1-devel \
    libb2-devel \
    libbz2-devel \
    libzstd-devel \
    lz4-devel \
    xz-devel \
    zlib-devel
```

# FAQ

## `error: libarchive error (code -1): Using external zstd program [errno: -1]`

### Problem

libarchive2-sys may attempt to shell out to zstd, such as when building Debian family packages.

This can happen when the zstd (header) package is missing. Or was missing at the time when chiri's dependencies were initially compiled.

### Solution

Fully rebuild chiri, including dependencies, in a way that targets the zstd library, rather than zstd executables.

1. Ensure that your operating system's zstd header package is installed.
2. Run `cargo clean` to reset cargo's wrecked libarchive2-sys cache.
3. Recompile chiri.
