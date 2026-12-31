# Authenticator (altafino) — run `make` for the list of commands.
#
# Conventions: every target checks its own prerequisites and says what to do
# when something is missing. Targets that touch GitHub or your system ask
# before acting (skip the prompt with YES=1).

SHELL        := bash
.SHELLFLAGS  := -eu -o pipefail -c
.DEFAULT_GOAL := help
MAKEFLAGS    += --no-print-directory

REPO         := altafino/authenticator
PKG          := altafino-authenticator
APP_BIN      := target/release/altafino-authenticator
VERSION_NOW  := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
BRANCH       := $(shell git branch --show-current 2>/dev/null)
DIST         := dist
LOCALPKG     := build/arch-local

# ---------------------------------------------------------------- styling
ifneq ($(NO_COLOR),)
  B :=
  D :=
  G :=
  Y :=
  R :=
  C :=
  N :=
else
  B := \033[1m
  D := \033[2m
  G := \033[32m
  Y := \033[33m
  R := \033[31m
  C := \033[36m
  N := \033[0m
endif

say  = printf "$(C)▸$(N) %b\n" $(1)
ok   = printf "$(G)✔$(N) %b\n" $(1)
warn = printf "$(Y)!$(N) %b\n" $(1)
die  = { printf "$(R)✘ %b$(N)\n" $(1) >&2; exit 1; }
need = command -v $(1) >/dev/null || $(call die,"'$(1)' is not installed — $(2)")
confirm = if [ "$(YES)" != "1" ]; then read -r -p "$$(printf '$(Y)?$(N) %b [y/N] ' $(1))" a; [[ "$$a" =~ ^[Yy]$$ ]] || $(call die,"Aborted."); fi

##@ Getting started

.PHONY: help
help: ## Show this help
	@printf "\n$(B)Authenticator$(N) $(D)v$(VERSION_NOW) · branch $(BRANCH)$(N)\n"
	@awk 'BEGIN {FS = ":.*?## "} \
	  /^##@/ { printf "\n$(B)%s$(N)\n", substr($$0, 5); next } \
	  /^[a-zA-Z0-9_-]+:.*?## / { printf "  $(C)make %-18s$(N) %s\n", $$1, $$2 }' $(MAKEFILE_LIST)
	@printf "\n$(D)Options: YES=1 skips confirmations · NO_COLOR=1 plain output$(N)\n"
	@printf "$(D)Examples: make install · make release VERSION=0.2.0 · make download$(N)\n\n"

.PHONY: doctor
doctor: ## Check that every tool this project needs is installed
	@fail=0; \
	check() { if command -v "$$1" >/dev/null; then printf "  $(G)✔$(N) %-14s %s\n" "$$1" "$$($$1 --version 2>/dev/null | head -1)"; \
	          else printf "  $(R)✘$(N) %-14s missing — %s\n" "$$1" "$$2"; fail=1; fi; }; \
	printf "$(B)Build tools$(N)\n"; \
	check cargo   "install Rust: https://rustup.rs"; \
	check pnpm    "npm i -g pnpm"; \
	check node    "install Node.js 20+"; \
	printf "$(B)Release & packaging$(N)\n"; \
	check gh      "pacman -S github-cli, then: gh auth login"; \
	check git     ""; \
	check makepkg "Arch/Manjaro only (used by make install)"; \
	printf "$(B)Optional$(N)\n"; \
	cargo tauri --version >/dev/null 2>&1 && printf "  $(G)✔$(N) %-14s %s\n" "cargo tauri" "$$(cargo tauri --version)" \
	  || printf "  $(Y)!$(N) %-14s missing — cargo install tauri-cli --locked (needed for dev/bundle)\n" "cargo tauri"; \
	pkg-config --exists webkit2gtk-4.1 2>/dev/null && printf "  $(G)✔$(N) %-14s %s\n" "webkit2gtk" "$$(pkg-config --modversion webkit2gtk-4.1)" \
	  || printf "  $(Y)!$(N) %-14s missing — pacman -S webkit2gtk-4.1\n" "webkit2gtk"; \
	gh auth status >/dev/null 2>&1 && printf "  $(G)✔$(N) %-14s logged in\n" "gh auth" || printf "  $(Y)!$(N) %-14s run: gh auth login\n" "gh auth"; \
	[ $$fail = 0 ] && printf "\n$(G)All required tools present.$(N)\n" || { printf "\n$(R)Install the missing tools above.$(N)\n"; exit 1; }

.PHONY: setup
setup: ## Install UI dependencies (run once after cloning)
	@$(call need,pnpm,npm i -g pnpm)
	@$(call say,"Installing UI dependencies…")
	@pnpm --dir ui install --frozen-lockfile
	@$(call ok,"Ready. Try: make dev")

##@ Develop

.PHONY: dev
dev: ui/node_modules ## Run the app with hot reload
	@$(call need,cargo,install Rust: https://rustup.rs)
	@cargo tauri --version >/dev/null 2>&1 || $(call die,"tauri CLI missing — cargo install tauri-cli --locked")
	@cd src-tauri && cargo tauri dev

.PHONY: dev-safe
dev-safe: ui/node_modules ## Run with a throw-away secret store + data dir (never touches your real data)
	@tmp=$$(mktemp -d); $(call warn,"Sandbox: $$tmp (in-memory secrets, deleted data on exit)"); \
	trap 'rm -rf "$$tmp"' EXIT; \
	cd src-tauri && XDG_DATA_HOME=$$tmp/data XDG_CONFIG_HOME=$$tmp/config XDG_CACHE_HOME=$$tmp/cache \
	  AUTHENTICATOR_SECRET_BACKEND=memory cargo tauri dev

.PHONY: test
test: ## Run all Rust tests (add DB=<copy of a GNOME db> to test against it)
	@$(call say,"Running tests…")
	@$(if $(DB),AUTHENTICATOR_TEST_DB="$(DB)") cargo test --workspace
	@$(call ok,"All tests passed")

.PHONY: e2e
e2e: ui/node_modules ## Run the end-to-end UI tests (Linux; needs WebKitWebDriver + oathtool + xclip; isolated data)
	@$(call need,WebKitWebDriver,install the WebKitGTK WebDriver (Arch: webkit2gtk-4.1, Debian/Ubuntu: webkit2gtk-driver))
	@$(call need,oathtool,install oath-toolkit)
	@$(call need,xclip,install xclip)
	@$(call say,"Running end-to-end tests…")
	@tests/e2e/run.sh
	@$(call ok,"End-to-end tests passed")

.PHONY: check
check: ui/node_modules ## Type-check the UI and lint the Rust code
	@pnpm --dir ui check
	@cargo clippy --workspace --all-targets -q
	@$(call ok,"Checks passed")

.PHONY: fmt
fmt: ## Format the Rust code
	@cargo fmt --all
	@$(call ok,"Formatted")

ui/node_modules: ui/package.json ui/pnpm-lock.yaml
	@$(MAKE) setup
	@touch $@

##@ Build & install (this machine)

.PHONY: build
build: ui/node_modules ## Build the release binary (target/release)
	@$(call say,"Building release binary…")
	@pnpm --dir ui build
	@cargo build --release -p authenticator --features custom-protocol
	@cp target/release/authenticator $(APP_BIN)
	@$(call ok,"Built $(APP_BIN)")

.PHONY: run
run: build ## Build and start the release binary
	@$(APP_BIN)

.PHONY: bundle
bundle: ui/node_modules ## Build installers for this OS (Linux: .deb .rpm .AppImage)
	@cargo tauri --version >/dev/null 2>&1 || $(call die,"tauri CLI missing — cargo install tauri-cli --locked")
	@cd src-tauri && NO_STRIP=true cargo tauri build
	@$(call ok,"Installers are in target/release/bundle/")

.PHONY: install
install: ## Install the CURRENT code as a pacman package (Arch/Manjaro)
	@$(call need,makepkg,this target is for Arch/Manjaro — use make install-user elsewhere)
	@[ -z "$$(git status --porcelain)" ] || $(call warn,"Uncommitted changes are NOT included (the package builds the last commit).")
	@rev=$$(git rev-parse --short HEAD); \
	base=$$(sed -n 's/^pkgver=//p' packaging/arch/PKGBUILD); \
	n=$$(git rev-list --count $$(git describe --tags --abbrev=0 2>/dev/null)..HEAD 2>/dev/null || git rev-list --count HEAD); \
	ver="$$base.r$$n.g$$rev"; \
	$(call say,"Building package $$ver from commit $$rev…"); \
	rm -rf $(LOCALPKG) && mkdir -p $(LOCALPKG); \
	sed -e "s|^source=.*|source=(\"\$$pkgname::git+file://$(CURDIR)#commit=$$rev\")|" \
	    -e "s|^pkgver=.*|pkgver=$$ver|" -e "s|^pkgrel=.*|pkgrel=1|" packaging/arch/PKGBUILD > $(LOCALPKG)/PKGBUILD; \
	cd $(LOCALPKG) && makepkg -f --noconfirm --nocheck >makepkg.log 2>&1 \
	  || { tail -30 makepkg.log; $(call die,"Package build failed — full log: $(LOCALPKG)/makepkg.log"); }; \
	pkg=$$(ls -t *.pkg.tar.zst | head -1); \
	$(call say,"Installing $$(basename $$pkg) (needs sudo)…"); \
	sudo pacman -U --noconfirm $$pkg
	@$(call ok,"Installed. Start it from the app grid: Authenticator (altafino)")

.PHONY: install-release
install-release: ## Install the latest TAGGED version as a pacman package
	@$(call need,makepkg,this target is for Arch/Manjaro)
	@$(call say,"Building v$$(sed -n 's/^pkgver=//p' packaging/arch/PKGBUILD) from GitHub…")
	@cd packaging/arch && makepkg -si --noconfirm --cleanbuild
	@$(call ok,"Installed")

.PHONY: uninstall
uninstall: ## Remove the pacman package (your accounts and secrets stay untouched)
	@pacman -Q $(PKG) >/dev/null 2>&1 || $(call die,"$(PKG) is not installed")
	@$(call confirm,"Remove $(PKG)?")
	@sudo pacman -R --noconfirm $(PKG)
	@$(call ok,"Removed. Settings remain in ~/.config/com.altafino.authenticator")

.PHONY: install-user
install-user: build ## Install into ~/.local (any Linux, no root)
	@install -Dm755 $(APP_BIN) ~/.local/bin/$(PKG)
	@install -Dm644 src-tauri/icons/128x128.png ~/.local/share/icons/hicolor/128x128/apps/com.altafino.authenticator.png
	@install -Dm644 packaging/flatpak/com.altafino.authenticator.desktop ~/.local/share/applications/com.altafino.authenticator.desktop
	@update-desktop-database ~/.local/share/applications 2>/dev/null || true
	@$(call ok,"Installed to ~/.local/bin/$(PKG)")
	@case ":$$PATH:" in *":$$HOME/.local/bin:"*) ;; *) $(call warn,"~/.local/bin is not on your PATH");; esac

.PHONY: uninstall-user
uninstall-user: ## Remove the ~/.local install
	@rm -f ~/.local/bin/$(PKG) ~/.local/share/applications/com.altafino.authenticator.desktop \
	       ~/.local/share/icons/hicolor/128x128/apps/com.altafino.authenticator.png
	@$(call ok,"Removed from ~/.local")

##@ Release (GitHub)

.PHONY: release
release: ## Bump version, tag and publish installers: make release VERSION=0.2.0
	@$(call need,gh,pacman -S github-cli)
	@[ -n "$(VERSION)" ] || $(call die,"Usage: make release VERSION=x.y.z   (current: $(VERSION_NOW))")
	@[[ "$(VERSION)" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$$ ]] || $(call die,"VERSION must look like 1.2.3")
	@! git rev-parse -q --verify "refs/tags/v$(VERSION)" >/dev/null || $(call die,"Tag v$(VERSION) already exists — use make release-rebuild TAG=v$(VERSION)")
	@[ -z "$$(git status --porcelain)" ] || $(call die,"Commit or stash your changes first")
	@printf "\n  $(B)Release v$(VERSION)$(N)  $(D)(was $(VERSION_NOW), branch $(BRANCH))$(N)\n"
	@printf "  1. bump version in Cargo.toml, tauri.conf.json, ui/package.json, PKGBUILD, metainfo\n"
	@printf "  2. commit + tag v$(VERSION), push $(BRANCH) and the tag\n"
	@printf "  3. GitHub builds .AppImage .deb .rpm .flatpak .dmg .msi into a draft release\n\n"
	@$(call confirm,"Go ahead?")
	@sed -i 's/^version = "$(VERSION_NOW)"/version = "$(VERSION)"/' Cargo.toml
	@sed -i 's/"version": "$(VERSION_NOW)"/"version": "$(VERSION)"/' src-tauri/tauri.conf.json ui/package.json
	@sed -i 's/^pkgver=.*/pkgver=$(VERSION)/; s/^pkgrel=.*/pkgrel=1/' packaging/arch/PKGBUILD
	@sed -i 's|<releases>|<releases>\n    <release version="$(VERSION)" date="'"$$(date +%F)"'"/>|' packaging/flatpak/com.altafino.authenticator.metainfo.xml
	@cargo metadata --format-version 1 >/dev/null
	@git add Cargo.toml Cargo.lock src-tauri/tauri.conf.json ui/package.json packaging/arch/PKGBUILD packaging/flatpak/com.altafino.authenticator.metainfo.xml
	@git commit -qm "release: v$(VERSION)"
	@git tag -a "v$(VERSION)" -m "v$(VERSION)"
	@git push -q origin "$(BRANCH)" "v$(VERSION)"
	@$(call ok,"Pushed v$(VERSION). Building installers on GitHub…")
	@printf "  $(D)Follow it with: make release-status   ·   then: make download$(N)\n"

.PHONY: release-status
release-status: ## Show the latest release build and what's in the draft
	@$(call need,gh,pacman -S github-cli)
	@gh run list --workflow release.yml --limit 3
	@tag=$${TAG:-$$(git describe --tags --abbrev=0)}; printf "\n$(B)Assets in $$tag$(N)\n"; \
	gh release view "$$tag" --json assets,isDraft --jq '(if .isDraft then "  (draft — not public yet)" else "  (published)" end), (.assets[] | "  \(.name)  \(.size/1048576|floor) MB")' 2>/dev/null \
	  || $(call warn,"No release for $$tag yet")

.PHONY: release-watch
release-watch: ## Follow the running release build live
	@$(call need,gh,pacman -S github-cli)
	@id=$$(gh run list --workflow release.yml --limit 1 --json databaseId --jq '.[0].databaseId'); \
	gh run watch "$$id" --interval 20 --exit-status && $(call ok,"Release build finished") || $(call die,"Release build failed — gh run view $$id --log-failed")

.PHONY: release-rebuild
release-rebuild: ## Rebuild an existing tag: make release-rebuild TAG=v0.1.0 [PLATFORM=linux]
	@$(call need,gh,pacman -S github-cli)
	@[ -n "$(TAG)" ] || $(call die,"Usage: make release-rebuild TAG=v0.1.0 [PLATFORM=all|linux|macos|windows]")
	@gh workflow run release.yml --ref "$(BRANCH)" -f tag="$(TAG)" -f platform="$${PLATFORM:-all}"
	@$(call ok,"Started. Follow with: make release-watch")

.PHONY: download
download: ## Download the installers of a release into dist/ (TAG=v0.1.0, default latest)
	@$(call need,gh,pacman -S github-cli)
	@tag=$${TAG:-$$(git describe --tags --abbrev=0)}; mkdir -p $(DIST)/$$tag; \
	$(call say,"Downloading $$tag into $(DIST)/$$tag…"); \
	gh release download "$$tag" --dir $(DIST)/$$tag --clobber; \
	ls -1 $(DIST)/$$tag | sed 's/^/  /'

.PHONY: publish
publish: ## Make the draft release public: make publish [TAG=v0.1.0]
	@$(call need,gh,pacman -S github-cli)
	@tag=$${TAG:-$$(git describe --tags --abbrev=0)}; \
	$(call confirm,"Publish $$tag (visible to everyone with repo access)?"); \
	gh release edit "$$tag" --draft=false --latest && $(call ok,"Published $$tag")

##@ Housekeeping

.PHONY: ci-status
ci-status: ## Show recent CI runs for this branch
	@gh run list --branch "$(BRANCH)" --limit 5

.PHONY: clean
clean: ## Remove build outputs (target/, ui/dist, build/, dist/)
	@$(call confirm,"Delete target/, ui/dist, build/ and dist/?")
	@cargo clean
	@rm -rf ui/dist build $(DIST)
	@$(call ok,"Clean")
