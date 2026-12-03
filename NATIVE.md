# NATIVE DEPENDENCIES

Some Rust dependencies rely on native C/C++ resources.

# RUNTIME

* [acl](https://savannah.nongnu.org/git/?group=acl)
* [BLAKE2](https://github.com/BLAKE2/libb2)
* [bzip2](https://sourceware.org/bzip2/)
* [lz4](https://lz4.org/)
* [xml2](https://gitlab.gnome.org/GNOME/libxml2)
* [xz](https://tukaani.org/xz/)
* [zlib](https://zlib.net/)
* [zstd](https://meta.github.io/zstd/)

## Alpine Linux

```sh
sudo apk add -U \
    acl \
    libb2 \
    libbz2 \
    libgcrypt \
    libssl3 \
    libxml2 \
    lz4-libs \
    xz \
    zlib \
    zstd
```

## Arch Linux

```sh
sudo pacman -Syu --needed \
    acl \
    base-devel \
    bzip2 \
    clang \
    cmake \
    libb2 \
    libgcrypt \
    libxml2 \
    lz4 \
    openssl \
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
    libgcrypt20 \
    liblz4-1 \
    liblzma5 \
    libssl3t64 \
    libxml2 \
    libzstd1 \
    zlib1g
```

## FreeBSD

```sh
sudo pkg install -y \
    libb2 \
    libgcrypt \
    liblz4 \
    libtool \
    libxml2
```

## Gentoo

```sh
sudo emaint sync && \
sudo emerge --noreplace \
    app-arch/bzip2 \
    app-arch/lz4 \
    app-arch/xz-utils \
    app-arch/zstd \
    app-crypt/libb2 \
    dev-libs/libgcrypt \
    dev-libs/libxml2 \
    dev-libs/openssl \
    sys-apps/acl \
    sys-libs/zlib
```

## macOS (Homebrew)

```sh
xcode-select --install
brew install -y \
    bzip2 \
    libb2 \
    libgcrypt \
    libxml2 \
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
    libgcrypt \
    libxml2 \
    libzstd \
    lz4 \
    openssl-libs \
    xz \
    zlib
```

## Windows

```powershell
vcpkg install zlib bzip2 liblzma lz4 zstd libb2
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
    clang-dev \
    cmake \
    libb2-dev \
    libgcrypt-dev \
    libxml2-dev \
    lz4-dev \
    openssl-dev \
    xz-dev \
    zlib-dev \
    zstd-dev
```

## Arch Linux

```sh
sudo pacman -Syu --needed \
    acl \
    base-devel \
    bzip2 \
    clang \
    cmake \
    libb2 \
    libgcrypt \
    libxml2 \
    lz4 \
    openssl \
    xz \
    zlib \
    zstd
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
    libgcrypt20-dev \
    liblz4-dev \
    liblzma-dev \
    libssl-dev \
    libxml2-dev \
    libzstd-dev \
    zlib1g-dev
```

## FreeBSD

```sh
sudo pkg install -y \
    autoconf \
    automake \
    cmake \
    gmake \
    libb2 \
    libgcrypt \
    liblz4 \
    libtool \
    libxml2
```

## Gentoo

```sh
sudo emerge --sync
sudo emerge --ask --noreplace \
    app-arch/bzip2 \
    app-arch/lz4 \
    app-arch/xz-utils \
    app-arch/zstd \
    app-crypt/libb2 \
    dev-build/cmake \
    dev-libs/libgcrypt \
    dev-libs/libxml2 \
    dev-libs/openssl \
    llvm-core/clang \
    make \
    sys-apps/acl \
    sys-devel/gcc \
    sys-libs/zlib
```

## macOS (Homebrew)

```sh
xcode-select --install
brew install -y \
    bzip2 \
    cmake \
    libb2 \
    libgcrypt \
    libxml2 \
    lz4 \
    openssl \
    xz \
    zlib \
    zstd
```

## RHEL

```sh
sudo dnf install -y \
    @development-tools \
    bzip2-devel \
    clang \
    cmake \
    libacl-devel \
    libb2-devel \
    libgcrypt-devel \
    libxml2-devel \
    libzstd-devel \
    lz4-devel \
    openssl-devel \
    xz-devel \
    zlib-devel
```

## Windows

```powershell
choco install llvm cmake -y --installargs 'ADD_CMAKE_TO_PATH=System'
vcpkg install zlib bzip2 libgcrypt liblzma libxml2 lz4 zstd libb2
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
