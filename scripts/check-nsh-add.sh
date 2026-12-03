#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo metadata --no-deps --format-version 1 | jq -er '.packages[] | select(.name == "nsh-pdf-export") | .version')
package=$PWD/target/package/nsh-pdf-export-$version
[ -d "$package" ] || tar xzf "$package.crate" -C target/package

app=$(mktemp -d)
cd "$app"
echo '{ "name": "consumer", "id": "dev.supernsh.consumer", "entry": "App.tsx" }' > nsh.json
cat > App.tsx <<'TSX'
import { mount, Text } from "nsh";
import * as lib from "nsh-pdf-export";

mount(() => <Text>{Object.keys(lib).join(",")}</Text>);
TSX
nsh init .
nsh add --path "$package"
nsh check
nsh build
