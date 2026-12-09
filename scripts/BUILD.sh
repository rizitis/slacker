#!/bin/bash
# build slacker and keep a log for the release page
# lives in scripts/; works from any directory (cds to the tree top first)

cd "$(dirname "$0")/.." || exit 1

TOML=slacker-cli/Cargo.toml
VER=$(awk -F'"' '/^\[/{p=($0=="[package]")} p && /^version[[:space:]]*=/{print $2; exit}' "$TOML" 2>/dev/null)
if [ -z "$VER" ]; then
  echo "cannot read the version from $TOML"
  exit 1
fi

LOG=/tmp/slacker-$VER-build.log
{
  echo "slacker: $VER (from $TOML)"
  echo "date:    $(date -u '+%Y-%m-%d %H:%M:%S UTC')"
  echo "kernel:  $(uname -srm)"
  echo "rustc:   $(rustc --version)"
  echo "cargo:   $(cargo --version)"
  echo "----"
  CARGO_TERM_COLOR=never bash slacker-master.SlackBuild 2>&1
  rc=$?
  echo "----"
  echo "exit: $rc"
} | tee "$LOG"
echo "log: $LOG"
