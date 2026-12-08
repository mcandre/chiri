# raygun

My Illudium Q-36 space modulator!

# RUNTIME REQUIREMENTS

* a UNIX-like environment (e.g. [WSL](https://learn.microsoft.com/en-us/windows/wsl/))

# BUILDTIME REQUIREMENTS

* [bash](https://www.gnu.org/software/bash/) 3+
* [curl](https://curl.se/)

# RUN

```sh
raygun
```

# REFRESH APPIMAGE RUNTIME CACHE

```sh
./cache-runtimes
```

# PACKAGE

```sh
chiri
```

# INSTALL

Identify your operating system and chipset.

Apply a corresponding installer in [.chiri/artifacts/](.chiri/artifacts).

# UNINSTALL

The majority of package managers support automated uninstall procedures. Consult your particular package manager's documentation.

Other package managers may use manual uninstall procedures.

## AppImage

Locate your `*.AppImage` file.

```sh
rm <AppImage>
```

## macOS

```sh
./uninstall.macos.sh
```
