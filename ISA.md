# ISA

Architecture naming conventions differ across the software industry.

We've compiled an index for some of the most common ones, by chipset, bitness, and computer resource context.

Find your chip!

## ARM (64-Bit)

| Context   | Name                             |
| --------- | -------------------------------- |
| AppImage  | `aarch64`                        |
| clang/gcc | `aarch64`                        |
| Debian    | `arm64`                          |
| FreeBSD   | `freebsd:[<os-version>:]aarch64` |
| Go        | `arm64`                          |
| macOS     | `arm64`                          |
| RHEL      | `aarch64`                        |
| Rust      | `aarch64`                        |
| TAR       | `aarch64`, et. al.               |
| uname     | `aarch64`, et. al.               |
| Windows   | `Arm64`                          |

## Intel (16-Bit)

| Context   | Name              |
| --------- | ----------------- |
| clang/gcc | `ia16`, et. al.   |
| DOS       | `8086`, et. al.   |
| Rust      | `code16`, et. al. |
| TAR       | `8086`, et. al.   |
| ZIP       | `80686`, et. al.  |

## Intel (32-Bit)

| Context   | Name                          |
| --------- | ----------------------------- |
| AppImage  | `i686`                        |
| clang/gcc | `i686`, et. al.               |
| Debian    | `i386`                        |
| FreeBSD   | `freebsd:[<os-version>:]i386` |
| Go        | `amd`                         |
| macOS     | `i386`                        |
| RHEL      | `i686`, et. al.               |
| Rust      | `x86_64`                      |
| TAR       | `i686`, et. al.               |
| uname     | `i686`, et. al.               |
| Windows   | `Intel`                       |
| ZIP       | `80686`, et. al.              |

## Intel (64-Bit)

| Context   | Name                           |
| --------- | ------------------------------ |
| AppImage  | `x86_64`                       |
| clang/gcc | `x86_64`                       |
| Debian    | `amd64`                        |
| FreeBSD   | `freebsd:[<os-version>:]amd64` |
| Go        | `amd64`                        |
| macOS     | `x86_64`                       |
| RHEL      | `x86_64`                       |
| Rust      | `x86_64`                       |
| TAR       | `x86_64`, et. al.              |
| uname     | `x86_64`, et. al.              |
| Windows   | `x64`                          |
| ZIP       | `x64`                          |

## Loong (64-Bit)

| Context   | Name                                 |
| --------- | ------------------------------------ |
| clang/gcc | `loongarch64`                        |
| Debian    | `loong64`                            |
| FreeBSD   | `freebsd:[<os-version>:]loongarch64` |
| Go        | `loong64`                            |
| RHEL      | `loongarch64`                        |
| Rust      | `loongarch64`                        |
| TAR       | `loongarch64`, et. al.               |
| uname     | `loongarch64`                        |

## RISC-V (64-Bit)

| Context   | Name                             |
| --------- | -------------------------------- |
| clang/gcc | `riscv64`                        |
| Debian    | `riscv64`                        |
| FreeBSD   | `freebsd:[<os-version>:]riscv64` |
| Go        | `riscv64`                        |
| RHEL      | `riscv64`                        |
| Rust      | `riscv64gc`, et. al              |
| TAR       | `riscv64`                        |
| uname     | `riscv64`                        |

## Chipset Independent

Packages that do not depend on any particular ISA.

| Context   | Name                       |
| --------- | -------------------------- |
| Debian    | `all`                      |
| FreeBSD   | `freebsd:[<os-version>:]*` |
| macOS     | `universal`                |
| RHEL      | `noarch`                   |
| TAR       | `noarch`, et. al.          |
| ZIP       | `all`, et. al.             |

Note that some platforms do not have a concept of architecture independent packages. You may create multiple redundant packages, one per concrete ISA.
