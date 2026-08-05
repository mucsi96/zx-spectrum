#!/usr/bin/env bash
# Combine the challenge worksheets into one printable PDF.
#
#   ./make-pdf.sh                   # 01..04 -> spectrum-basic-challenges.pdf
#   ./make-pdf.sh --with-solutions  # append loesungen.md at the end
#
# Needs pandoc + XeLaTeX — `nix develop` in this folder provides both.
set -euo pipefail
cd "$(dirname "$0")"

out=spectrum-basic-challenges.pdf
sheets=(0*.md)
if [[ "${1:-}" == "--with-solutions" ]]; then
  sheets+=(loesungen.md)
fi

# pandoc glues input files together without a page break, so slip a raw
# \newpage between every pair of sheets.
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
printf '\\newpage\n' > "$tmp/break.md"

inputs=("${sheets[0]}")
for f in "${sheets[@]:1}"; do
  inputs+=("$tmp/break.md" "$f")
done

pandoc -f markdown "${inputs[@]}" -o "$out" \
  --pdf-engine=xelatex \
  -V geometry:margin=2.2cm \
  -V fontsize=12pt \
  -V lang=de

echo "wrote $out (${sheets[*]})"
