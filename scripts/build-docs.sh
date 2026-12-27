#!/bin/sh
# Build the site: the documentation and the landing page. Copies the public documents
# into book/src, redirects the links to repository-only files to the repository, and runs
# mdbook. Then puts the landing page of site/ at the root of the result.
# Run "make docs" or "make docs-serve" from the repository root.

set -eu

public_docs="
README.md
docs/GETTING_STARTED.md
docs/CONNECTIONS.md
docs/CONSOLES.md
docs/DATA.md
docs/SETTINGS.md
docs/CLI.md
docs/SECURITY.md
docs/AI_COMPLETION.md
docs/ARCHITECTURE.md
docs/FEATURE-MAP.md
docs/KAFKA.md
docs/MONGODB.md
docs/ELASTICSEARCH.md
docs/PROMETHEUS.md
docs/LOKI.md
docs/REDIS.md
docs/CASSANDRA.md
docs/KEYMAP.md
docs/MCP.md
docs/RESULTS.md
docs/TOOLS.md
docs/UI.md
"

# Documents that stay out of the site. Their links point to the repository.
internal='DECISIONS|decisions/archive/[A-Za-z-]*|decisions/[a-z0-9-]*|INITIAL_PLAN|plan/[0-9a-z-]*|PAGINATION-VALIDATION'
blob='https://github.com/toninho09/sqln/blob/main'

root="$(cd "$(dirname "$0")/.." && pwd)"
src="$root/book/src"

# The sections of the split documents, one file each.
public_docs="$public_docs $(cd "$root" && ls docs/architecture/*.md docs/ui/*.md)"

mkdir -p "$src/docs/images" "$src/docs/architecture" "$src/docs/ui"
cp "$root/docs/images/"*.png "$src/docs/images/"

for file in $public_docs; do
  sed -E \
    -e "s#\]\((docs/|\.\./)?($internal)\.md#]($blob/docs/\\2.md#g" \
    -e "s#\]\((\.github/[^)#]+)#]($blob/\\1#g" \
    -e "s#\]\((scripts/[^)#]+)#]($blob/\\1#g" \
    -e "s#\]\((LICENSE-[^)#]+)#]($blob/\\1#g" \
    -e "s#\]\((\\.\\./README\\.md)#](../introduction.md#g" \
    "$root/$file" > "$src/$file"
done
# The root of the site is the landing page, so the README is the page "introduction".
mv "$src/README.md" "$src/introduction.md"

mdbook build "$root/book"
cp -R "$root/site/." "$root/book/book/"
# The links to the binaries name the version of Cargo.toml.
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)"
sed "s/@VERSION@/$version/g" "$root/site/index.html" > "$root/book/book/index.html"
