#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo metadata --no-deps --format-version 1 | jq -er '.packages[] | select(.name == "nsh-pdf-export") | .version')
package=$PWD/target/package/nsh-pdf-export-$version
if [ ! -d "$package" ]; then
  [ -f "$package.crate" ] || { echo "missing $package.crate; run scripts/publish-crates.sh verify first" >&2; exit 1; }
  tar xzf "$package.crate" -C target/package
fi

app=$(mktemp -d)
trap 'rm -rf "$app"' EXIT
cd "$app"
echo '{ "name": "consumer", "id": "dev.supernsh.consumer", "entry": "App.tsx" }' > nsh.json
cat > App.tsx <<'TSX'
import { mount, Text } from "nsh";
import { PdfExport } from "nsh-pdf-export";
import { memoryBackend } from "nsh-pdf-export/memory";
import { rustBackend } from "nsh-pdf-export/rust";

const pdf = new PdfExport(memoryBackend());
const label = `${typeof pdf.createPdf}:${typeof rustBackend}`;

mount(() => <Text>{label}</Text>);
TSX
nsh init .
nsh add --path "$package"
nsh check
nsh build
sed -i.bak 's/PdfExport/PdfExporth/g' App.tsx
if nsh check > check.log 2>&1; then echo "nsh check accepted a misspelled import" >&2; exit 1; fi
grep -q "PdfExporth" check.log
