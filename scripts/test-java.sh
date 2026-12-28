#!/usr/bin/env bash
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
javac --release 11 -Xlint:all -Werror -d "$WORK" \
  "$ROOT/android/src/dev/supernsh/nsh/pdf/SafeSave.java" "$ROOT/tests/java/SafeSaveTest.java"
java -cp "$WORK" dev.supernsh.nsh.pdf.SafeSaveTest
