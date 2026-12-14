#!/bin/sh
# Print one part of a Markdown document, so an agent reads a section and not
# the whole file.
#
#   scripts/doc-section.sh --toc FILE [DEPTH]   headings with their line
#                                               numbers; DEPTH 2 keeps # and ##
#   scripts/doc-section.sh FILE 'heading'       the section whose heading
#                                               contains the text
#                                               (case-insensitive), with its
#                                               subsections
#   scripts/doc-section.sh --top FILE 'heading' the same section up to its
#                                               first subheading, then the list
#                                               of its subheadings
#   scripts/doc-section.sh --find 'text' [PATH...]
#                                               headings that contain the text
#                                               in the .md files of each PATH
#                                               (default: AGENTS.md and docs/,
#                                               without docs/decisions/archive/)
#
# Lines inside fenced code blocks are not headings. When more than one heading
# matches a section request, the script lists them and fails: repeat with a
# longer text.
set -eu

usage() {
    echo "usage: $0 --toc FILE [DEPTH] | $0 [--top] FILE 'heading' | $0 --find 'text' [PATH...]" >&2
    exit 2
}

need_file() {
    [ -f "$1" ] || { echo "$0: no file $1" >&2; exit 2; }
}

[ $# -ge 2 ] || usage

case $1 in
--toc)
    [ $# -le 3 ] || usage
    need_file "$2"
    depth=${3:-9}
    awk -v depth="$depth" '
        /^```/ { fence = !fence; next }
        !fence && /^#+ / { match($0, /^#+/); if (RLENGTH <= depth) print NR ": " $0 }
    ' "$2"
    exit 0
    ;;
--find)
    want=$2
    shift 2
    skip=
    [ $# -gt 0 ] || { set -- AGENTS.md docs; skip=docs/decisions/archive/; }
    for path in "$@"; do
        if [ -d "$path" ]; then find "$path" -name '*.md' -type f; else need_file "$path"; echo "$path"; fi
    done | sort | while IFS= read -r file; do
        case "$file" in "$skip"*) [ -n "$skip" ] && continue ;; esac
        echo "$file"
    done | while IFS= read -r file; do
        awk -v want="$want" -v file="$file" '
            /^```/ { fence = !fence; next }
            !fence && /^#+ / && index(tolower($0), tolower(want)) > 0 { print file ":" NR ": " $0 }
        ' "$file"
    done
    exit 0
    ;;
--top)
    [ $# -eq 3 ] || usage
    top=1
    file=$2
    want=$3
    ;;
*)
    [ $# -eq 2 ] || usage
    top=0
    file=$1
    want=$2
    ;;
esac
need_file "$file"

awk -v want="$want" -v top="$top" '
    function level(line) { match(line, /^#+/); return RLENGTH }
    { lines[NR] = $0 }
    /^```/ { fence = !fence; next }
    !fence && /^#+ / {
        head[NR] = level($0)
        if (index(tolower($0), tolower(want)) > 0) { hits[++n] = NR }
    }
    END {
        if (n == 0) { print "no heading contains: " want > "/dev/stderr"; exit 1 }
        if (n > 1) {
            print n " headings contain: " want > "/dev/stderr"
            for (i = 1; i <= n; i++) print hits[i] ": " lines[hits[i]] > "/dev/stderr"
            exit 1
        }
        start = hits[1]; lv = head[start]; sub_start = 0
        for (i = start; i <= NR; i++) {
            if (i > start && (i in head) && head[i] <= lv) break
            if (top && i > start && (i in head)) {
                if (!sub_start) { sub_start = i; print ""; print "Subsections (read one with its heading):" }
                print i ": " lines[i]
                continue
            }
            if (!sub_start) print lines[i]
        }
    }
' "$file"
