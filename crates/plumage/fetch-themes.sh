#!/usr/bin/env bash
# Downloads the Gogh themes named in themes.txt to themes/.
# Other paths can be given: fetch-themes.sh [names.txt] [folder]
# Names that have no theme are listed on stderr. Needs curl and jq.
set -euo pipefail
export LC_ALL=C

root=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
names=${1:-$root/themes.txt}
out=${2:-$root/themes}
api=https://api.github.com/repos/Gogh-Co/Gogh/git/trees/master:themes
raw=https://raw.githubusercontent.com/Gogh-Co/Gogh/master/themes

# Sets REPLY to the name with only a-z and 0-9 left: "Catppuccin Frappé" and "Cobalt 2" are
# "Catppuccin Frappe" and "Cobalt2" at Gogh
key() {
    REPLY=${1//é/e}
    REPLY=${REPLY,,}
    REPLY=${REPLY//[!a-z0-9]/}
}

# Prints the themes to use for a name without an exact match, one per line, spelled as in "${themes[@]}".
# Printing nothing reports the name as missing.
variants() {
    local name=$1
}

listing=$(curl -fsSL --retry 3 "$api")
mapfile -t themes < <(jq -r '.tree[].path | select(endswith(".yml")) | rtrimstr(".yml")' <<<"$listing")
((${#themes[@]})) || { echo "No themes found at $api" >&2; exit 1; }

declare -A by_key
for theme in "${themes[@]}"; do
    key "$theme"
    by_key[$REPLY]=$theme
done

wanted=() missing=()
while IFS= read -r name || [[ -n $name ]]; do
    key "$name"
    [[ -n $REPLY ]] || continue
    if [[ -n ${by_key[$REPLY]:-} ]]; then
        wanted+=("${by_key[$REPLY]}")
        continue
    fi
    mapfile -t found < <(variants "$name")
    if ((${#found[@]})); then
        wanted+=("${found[@]}")
    else
        missing+=("$name")
    fi
done <"$names"

if ((${#wanted[@]})); then
    mapfile -t wanted < <(printf '%s\n' "${wanted[@]}" | sort -u)
    mkdir -p "$out"
    # one curl for all of them, which reuses its connections
    printf '%s\n' "${wanted[@]}" |
        jq -Rr --arg raw "$raw" --arg out "$out" \
            '"url = \("\($raw)/\(@uri).yml" | @json)\noutput = \("\($out)/\(.).yml" | @json)"' |
        curl -fsSL --retry 3 --parallel --parallel-max 8 --fail-early --config -
fi

echo "${#wanted[@]} themes in $out"
if ((${#missing[@]})); then
    printf 'No theme for: %s\n' "${missing[@]}" >&2
fi
