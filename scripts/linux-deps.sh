#!/usr/bin/env bash
# Notefy Linux system dependencies (needed by baseview/OpenGL/standalone).
# This exact list is the one documented in openspec/CONTRACTS.md §1. It was not
# executed by p0 because the bootstrap machine was Windows; CI (p3b) installs
# it on Ubuntu before building.
#
# Verified package set:
#   build-essential pkg-config libasound2-dev libjack-dev libgl1-mesa-dev
#   libx11-xcb-dev libxcb1-dev libxcb-icccm4-dev libxcb-dri2-0-dev
#   libxcb-randr0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev
#   libxcursor-dev python3
#
# Usage: sudo bash scripts/linux-deps.sh
set -euo pipefail

if ! command -v apt-get >/dev/null 2>&1; then
    echo "This script targets Debian/Ubuntu (apt-get). Install the equivalent packages for your distro." >&2
    exit 1
fi

sudo apt-get update
sudo apt-get install -y \
    build-essential pkg-config libasound2-dev libjack-dev libgl1-mesa-dev \
    libx11-xcb-dev libxcb1-dev libxcb-icccm4-dev libxcb-dri2-0-dev \
    libxcb-randr0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev \
    libxcursor-dev python3
