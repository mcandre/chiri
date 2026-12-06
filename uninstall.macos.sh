#!/bin/sh
set -eu
sudo rm /usr/local/bin/chiri
sudo pkgutil --forget com.github.mcandre.chiri
