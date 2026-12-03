# Copyright 2026 Joseph Anthony Abbott III
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

# Tags a release of Cargobay and pushes the tag, which starts the release
# workflow (.github/workflows/release.yml; docs/05-release.md, "Making a
# release"; ADR-0076). For maintainers: pushing stays the user's, and an
# agent never runs this (AGENTS.md rule 11).
#
#     make release VERSION=v0.1.0             # tag HEAD and push the tag
#     make release VERSION=v0.1.0 DRY_RUN=1   # check, and print the rest
#
# The tag ruleset blocks moving or deleting a pushed tag, so it first
# checks what the workflow's gate will: that VERSION is `v` and HEAD's
# workspace version, and that HEAD is on the remote's main. The gate also
# needs CI to have passed on HEAD.
#
# VERSION, REMOTE and DRY_RUN reach the recipe only as quoted shell
# variables, never as text pasted into it, and as given: make does not
# expand a `$(...)` in them. VERSION and REMOTE must be given on the
# command line: a stray one in the environment is refused. The recipe is
# one bash script, which stops at the first failure.

SHELL := /bin/bash
REMOTE ?= origin
VERSION_FROM := $(origin VERSION)
REMOTE_FROM := $(origin REMOTE)
override VERSION := $(value VERSION)
override REMOTE := $(value REMOTE)
override DRY_RUN := $(value DRY_RUN)
export VERSION REMOTE DRY_RUN

.PHONY: release
release:
	$(if $(filter environment%,$(VERSION_FROM) $(REMOTE_FROM)),$(error give VERSION and REMOTE on the command line, not in the environment))
	@set -euo pipefail; \
	if [[ ! "$${VERSION:-}" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$$ ]]; then \
	  echo 'usage: make release VERSION=v<version> [REMOTE=origin] [DRY_RUN=1]' >&2; \
	  exit 1; \
	fi; \
	if [[ ! "$$REMOTE" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$$ ]]; then \
	  echo 'error: REMOTE must be the name of a remote, such as origin' >&2; \
	  exit 1; \
	fi; \
	version=$$(git show HEAD:Cargo.toml | sed -n '/^\[workspace\.package\]/,/^\[/s/^version *= *"\([^"]*\)".*/\1/p'); \
	if [ "$$VERSION" != "v$$version" ]; then \
	  echo "error: HEAD's workspace version is $$version, so its tag is v$$version, not $$VERSION" >&2; \
	  exit 1; \
	fi; \
	git fetch --quiet "$$REMOTE" refs/heads/main; \
	if ! git merge-base --is-ancestor HEAD FETCH_HEAD; then \
	  echo "error: HEAD is not on $$REMOTE's main, and a release is made from main" >&2; \
	  exit 1; \
	fi; \
	status=0; \
	git ls-remote --exit-code --tags "$$REMOTE" "refs/tags/$$VERSION" > /dev/null || status=$$?; \
	case "$$status" in \
	  0) echo "error: $$REMOTE already has the tag $$VERSION" >&2; exit 1 ;; \
	  2) ;; \
	  *) exit 1 ;; \
	esac; \
	if [ -n "$${DRY_RUN:-}" ]; then \
	  run() { printf 'would run:'; printf ' %q' "$$@"; printf '\n'; }; \
	else \
	  run() { printf 'running:'; printf ' %q' "$$@"; printf '\n'; "$$@"; }; \
	fi; \
	if git rev-parse --quiet --verify "refs/tags/$$VERSION" > /dev/null; then \
	  if [ "$$(git rev-parse "refs/tags/$$VERSION^{commit}")" != "$$(git rev-parse HEAD)" ]; then \
	    echo "error: $$VERSION tags another commit here: remove it with git tag -d $$VERSION" >&2; \
	    exit 1; \
	  fi; \
	  echo "$$VERSION already tags HEAD here"; \
	else \
	  run git tag -a "$$VERSION" -m "Cargobay $${VERSION#v}"; \
	fi; \
	run git push "$$REMOTE" "refs/tags/$$VERSION"
