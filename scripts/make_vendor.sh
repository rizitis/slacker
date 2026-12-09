#!/bin/bash
#
# make-vendors.sh
#
# Generate vendored Cargo dependency tarballs for slacker-cli and
# slacker-gui, and place the resulting archives in <root>/vendors.
#
# Layout:
#   <root>/
#     slacker-cli/Cargo.toml
#     slacker-gui/Cargo.toml
#     vendors/
#     <script_dir>/make-vendors.sh
#
# Note: slacker-vendor-generate.py and slacker-vendor-verify.py must live
#       next to this script;
#       staging happens in the script's directory, so it can be
#       invoked from anywhere.

set -euo pipefail

# ---------------------------------------------------------------------------
# Paths
# ---------------------------------------------------------------------------

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(dirname "$SCRIPT_DIR")"
VENDORS_DIR="$ROOT/vendors"
CLI_SRC="$ROOT/slacker-cli"
GUI_SRC="$ROOT/slacker-gui"
FLATPAK_SRC="$ROOT/slacker-flatpak"
GENERATOR="slacker-vendor-generate.py"
VERIFIER="slacker-vendor-verify.py"
T=$(date)

readonly SCRIPT_DIR ROOT VENDORS_DIR CLI_SRC GUI_SRC FLATPAK_SRC GENERATOR VERIFIER

# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

log() {
    printf '\n---------- %s ----------\n\n' "$*"
}

# Print the version field of a crate's Cargo.toml.
crate_version() {
    awk -F'"' '/^version/ {print $2; exit}' "$1/Cargo.toml"
}

# Remove any previously generated archives from the vendors directory.
clean_vendors_dir() {
    mkdir -p "$VENDORS_DIR"
    pushd "$VENDORS_DIR" >/dev/null || exit 1
    ls -la
    rm -rf -- * || true
    popd >/dev/null || exit 1
}

# Run the vendor generator for a crate, stage its outputs, then verify them.
#   $1  crate source directory
#   $2  staging directory name (e.g. slacker-cli-vendor-1.2.3)
# --force: always run `cargo vendor`, so a vendor/ left from an older
# Cargo.lock is never reused. The verify step stops the script (set -e)
# if the archive does not match Cargo.lock and crates.io.
vendor_crate() {
    local src=$1
    local stage=$2

    python "$GENERATOR" --force "$src"
    mv vendor.tar.gz "$stage/$stage.tar.gz"
    mv vendor.json cargo-config.toml "$stage/"
    python "$VERIFIER" "$src" "$stage/$stage.tar.gz" --record "$stage/vendor.json"
}

# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

main() {
    cd "$SCRIPT_DIR" || exit 1
    clean_vendors_dir

    local cli_ver gui_ver flatpak_ver
    cli_ver="$(crate_version "$CLI_SRC")"
    gui_ver="$(crate_version "$GUI_SRC")"
    flatpak_ver="$(crate_version "$FLATPAK_SRC")"

    local cli_stage="slacker-cli-vendor-$cli_ver"
    local gui_stage="slacker-gui-vendor-$gui_ver"
    local flatpak_stage="slacker-flatpak-vendor-$flatpak_ver"
    local cli_tar="slacker-cli-$cli_ver.tar.gz"
    local gui_tar="slacker-gui-$gui_ver.tar.gz"
    local flatpak_tar="slacker-flatpak-$flatpak_ver.tar.gz"

    log "Creating staging directories"
    mkdir -p "$cli_stage" "$gui_stage" "$flatpak_stage"

    log "Generating vendor for slacker-cli $cli_ver"
    vendor_crate "$CLI_SRC" "$cli_stage"

    log "Generating vendor for slacker-gui $gui_ver"
    vendor_crate "$GUI_SRC" "$gui_stage"

    log "Generating vendor for slacker-flatpak $flatpak_ver"
    vendor_crate "$FLATPAK_SRC" "$flatpak_stage"

    log "Creating archives"
    tar --owner=0 --group=0 -cvzf "$cli_tar" "$cli_stage/"
    tar --owner=0 --group=0 -cvzf "$gui_tar" "$gui_stage/"
    tar --owner=0 --group=0 -cvzf "$flatpak_tar" "$flatpak_stage/"

    log "Moving archives to $VENDORS_DIR"
    mv "$cli_tar" "$gui_tar" "$flatpak_tar" "$VENDORS_DIR"
    minisign -Sm "$VENDORS_DIR"/"$cli_tar" -t "r-tz: $T"
    minisign -Sm "$VENDORS_DIR"/"$gui_tar" -t "r-tz: $T"
    minisign -Sm "$VENDORS_DIR"/"$flatpak_tar" -t "r-tz: $T"

    log "Make vendors.tar,gz minisign2 and md5sum"
    pushd $ROOT || exit 1
    tar --owner=0 --group=0 -cvzf /tmp/vendors.tar.gz vendors
    md5sum /tmp/vendors.tar.gz > /tmp/vendors.md5
    minisign -Sm "/tmp/vendors.tar.gz" -t "r-tz: $T"
    minisign -Sm "/tmp/vendors.md5" -t "r-tz: $T"

    popd || exit 1

    log "Cleaning up staging directories"
    rm -rf -- "$cli_stage/" "$gui_stage/" "$flatpak_stage/"
}

main "$@"
