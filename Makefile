# sqln developer targets.

Q = --quiet

# The debug binary and the Python packages that record the screens of SQLN.
PYTHON_ENV = cargo build $(Q) && \
	{ test -x target/screenshots/venv/bin/python || python3 -m venv target/screenshots/venv; } && \
	target/screenshots/venv/bin/pip install --quiet --disable-pip-version-check -r scripts/screenshots/requirements.txt

.PHONY: fmt lint-docs doc-impact lint test repeat-test test-changed test-integration bench check audit coverage docs docs-serve screenshots tapes

# Format all source files.
fmt:
	@cargo fmt --all

# Run the checks of the documents and the agent skills: document paths, skills,
# links, and the decision index. They compile nothing.
lint-docs:
	@scripts/check-doc-paths.sh
	@scripts/check-skills.sh
	@scripts/check-doc-links.sh
	@scripts/decisions-index.sh --check

# Print the documents that name or describe the files that differ from HEAD (or
# from BASE=<ref>). PATHS="<path> ..." uses only the changed files in these files
# or folders; USER_DOCS=1 leaves out the documents for agents. It only advises;
# it never fails.
doc-impact:
	@BASE=$(BASE) scripts/doc-impact.sh $(if $(USER_DOCS),--user-docs) $(PATHS)

# Run the linters. Use the test profile to reuse dependency builds.
# P narrows Clippy to one package, for example P=sqln-ui. The format check, the
# test-file check, the checks of lint-docs, and the check of unused pub code
# always cover the workspace.
lint:
	@cargo fmt --all --check
	@scripts/check-test-files.sh
	@$(MAKE) --no-print-directory lint-docs
	@scripts/check-unused-pub.sh
	@cargo clippy $(if $(P),-p $(P),--workspace) --all-targets --profile test $(Q) -- -D warnings

# Run the tests of all workspace crates. The database tests skip without the Docker stack.
# P narrows to one package, T to one test target (sqln for tests/, sqln_<crate>
# for the tests of a crate), and F to the tests whose name contains F, for example
# P=sqln T=sqln F=persist::. With one of them, cargo test runs the selection and
# the target fails when no test matched. Without them, the complete default suite
# runs through scripts/test-summary.sh, which prints one summary line.
test:
	@if [ -z "$(P)$(T)$(F)" ]; then exec scripts/test-summary.sh --tests; fi; \
	output="$$(cargo test $(if $(P),-p $(P),--workspace) $(if $(T),--test $(T)) $(F) 2>&1)"; status=$$?; \
	printf '%s\n' "$$output"; \
	if [ "$$status" -eq 0 ] && ! printf '%s\n' "$$output" | grep -Eq '^running [1-9][0-9]* tests?$$'; then \
		echo "make test: no test matched P='$(P)' T='$(T)' F='$(F)'" >&2; exit 1; \
	fi; \
	exit "$$status"

# Run a test N times (default 20) and count the failures, to prove that a test
# fails only sometimes and that a fix removes the failures. F=<test> is
# necessary; P and T select as in make test.
repeat-test:
	@F='$(F)' P='$(P)' T='$(T)' N='$(N)' scripts/repeat-test.sh

# Run the tests of the packages that differ from HEAD (or from BASE=<ref>) and of
# the packages that depend on them, through scripts/test-summary.sh. A change of
# the root Cargo files runs the workspace; a change of documents only runs nothing.
test-changed:
	@pkgs="$$(BASE=$(BASE) scripts/changed-packages.sh)"; \
	if [ -z "$$pkgs" ]; then echo "make test-changed: no package changed"; exit 0; fi; \
	SQLN_TEST_PACKAGES="$$pkgs" exec scripts/test-summary.sh --tests

# Run the database tests, one group of Docker databases at a time. DB selects
# groups, for example DB="sql mongodb". TLS=1 adds the TLS services of each group.
# Slow; run only for integration changes.
test-integration:
	@scripts/test-integration.sh $(if $(TLS),--tls) $(DB)

# Print the performance and memory reports (bench profile, thin LTO), then run the tests in
# tests/latency.rs (release build). Slow; run only on request.
bench:
	@cargo bench --bench hot_paths
	@cargo bench --bench kafka_filter
	@cargo bench --bench memory
	@cargo bench --bench rss
	@cargo test --release --test sqln -- latency:: --nocapture --test-threads=1

# Delivery gate: linters plus the full test suite. Slow; run once, at task end.
check: lint
	@scripts/test-summary.sh

# Write the images of the documentation into docs/images. Needs macOS or Linux, python3, and
# the font in scripts/screenshots/README.md. S selects scenarios, for example S=settings.
screenshots:
	@$(PYTHON_ENV)
	@target/screenshots/venv/bin/python -B scripts/screenshots/run.py $(S)

# Record the terminals of the landing page into site/landing: make tapes, or some tapes
# with make tapes S="hero redis".
tapes:
	@$(PYTHON_ENV)
	@target/screenshots/venv/bin/python -B scripts/screenshots/tapes.py $(S)

# Check the dependencies against the RustSec advisories. The exceptions are in
# deny.toml. Needs cargo-deny and the network.
audit:
	@command -v cargo-deny >/dev/null 2>&1 || { \
		echo "make audit needs cargo-deny: cargo install cargo-deny --locked"; exit 1; }
	@cargo deny check advisories

# Print the test coverage. Writes lcov and HTML under target/coverage. Needs
# cargo-llvm-cov (cargo install cargo-llvm-cov) and the llvm-tools-preview
# component. The database tests skip without the Docker stack, so their code
# stays out of the report. Slow; run only on request.
coverage:
	@command -v cargo-llvm-cov >/dev/null 2>&1 || { \
		echo "make coverage needs cargo-llvm-cov: cargo install cargo-llvm-cov"; \
		rustup component add llvm-tools-preview 2>/dev/null || true; exit 1; }
	@cargo llvm-cov --workspace --lcov --output-path target/coverage/lcov.info \
		--html --output-dir target/coverage

# Build the site, the documentation and the landing page, into book/book.
docs:
	@scripts/build-docs.sh

# Serve the site, with the landing page, at http://localhost:3000/.
docs-serve:
	@scripts/build-docs.sh
	@echo "The site is at http://localhost:3000/. Stop it with Ctrl+C."
	@python3 -m http.server 3000 --bind 127.0.0.1 --directory book/book
