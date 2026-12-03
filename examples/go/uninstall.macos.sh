#!/bin/sh
set -eu
sudo rm /usr/local/bin/raygun
sudo pkgutil --forget test.mars.raygun
