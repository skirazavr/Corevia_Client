#!/usr/bin/env bash
# Prints the body of the `## [<tag>] — <date>` section of a Keep-a-Changelog style file
# (everything between that heading and the next `## [` heading), with surrounding blank
# lines trimmed.
#
# Usage: extract_release_notes.sh <tag> [changelog-path]
#   <tag>             e.g. v1.0.2
#   [changelog-path]  defaults to CHANGELOG.md
#
# Exit status: 0 on success (output may be empty when the section does not exist),
#              2 when the changelog file is missing.
set -euo pipefail

tag="${1:?usage: extract_release_notes.sh <tag> [changelog-path]}"
file="${2:-CHANGELOG.md}"

if [ ! -f "$file" ]; then
  echo "changelog file not found: $file" >&2
  exit 2
fi

tr -d '\r' < "$file" | awk -v tag="$tag" '
  index($0, "## [" tag "]") == 1 { found = 1; next }
  found && index($0, "## [") == 1 { exit }
  found { lines[++n] = $0 }
  END {
    s = 1
    while (s <= n && lines[s] ~ /^[[:space:]]*$/) s++
    e = n
    while (e >= s && lines[e] ~ /^[[:space:]]*$/) e--
    for (i = s; i <= e; i++) print lines[i]
  }
'
