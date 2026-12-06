#!/usr/bin/env bash
# Install IrieBook system dependencies on CachyOS / Arch Linux.

set -euo pipefail

PACMAN_PACKAGES=(
    base-devel
    appmenu-gtk-module
    calibre
    curl
    file
    fuse2
    git
    gtk3
    jq
    just
    libayatana-appindicator
    librsvg
    nodejs
    npm
    openssl
    podman
    pkgconf
    rustup
    texlive-fontsextra
    texlive-fontsrecommended
    texlive-latex
    texlive-latexextra
    texlive-latexrecommended
    texlive-xetex
    webkit2gtk-4.1
    wget
)

E2E_PACMAN_PACKAGES=(
    webkitgtk-6.0
    xdotool
)

INSTALL_E2E=false
INSTALL_TAURI_DRIVER=false
DRY_RUN=false

usage() {
    cat <<'USAGE'
Usage: scripts/install-arch-deps.sh [OPTIONS]

Installs the system packages needed to build and run IrieBook on CachyOS / Arch.

Options:
  --with-e2e             Install optional UI E2E test dependencies.
  --with-tauri-driver    Install tauri-driver with cargo install --locked.
                         Implied by --with-e2e.
  --no-aur               Deprecated. No AUR packages are used anymore.
  --dry-run              Print what would be installed without changing the system.
  -h, --help             Show this help.

Core groups covered:
  - Build/dev: base-devel, rustup, nodejs, npm, pkgconf, openssl, podman
  - Runtime: git, calibre, pandoc-cli (or pandoc-bin / pandoc)
  - PDF: texlive-xetex, KOMA-Script, LaTeX extras, plus recommended/extra TeX fonts
  - Tauri Linux: webkit2gtk-4.1, libayatana-appindicator, librsvg

E2E notes:
  - webkitgtk-6.0 provides /usr/bin/WebKitWebDriver for the tauri-driver
    based UI E2E tests. Arch does not ship the driver in webkit2gtk-4.1,
    and the AUR webkit2gtk-driver package has been removed.
USAGE
}

log() {
    printf '[irie-deps] %s\n' "$1"
}

die() {
    printf '[irie-deps] ERROR: %s\n' "$1" >&2
    exit 1
}

pacman_target_installed() {
    local target=$1
    local member
    local group_members=()

    if pacman -Qq "$target" >/dev/null 2>&1; then
        return 0
    fi

    if pacman -Si "$target" >/dev/null 2>&1; then
        return 1
    fi

    mapfile -t group_members < <(pacman -Sgq "$target" 2>/dev/null | sort -u)
    if [[ "${#group_members[@]}" -eq 0 ]]; then
        return 1
    fi

    for member in "${group_members[@]}"; do
        if ! pacman -Qq "$member" >/dev/null 2>&1; then
            return 1
        fi
    done

    return 0
}

pacman_target_known() {
    local target=$1
    local group_members=()

    if pacman -Si "$target" >/dev/null 2>&1; then
        return 0
    fi

    mapfile -t group_members < <(pacman -Sgq "$target" 2>/dev/null | sort -u)
    [[ "${#group_members[@]}" -gt 0 ]]
}

resolve_pandoc_package() {
    local candidate

    # These packages all provide the same `pandoc` command: the prebuilt
    # `pandoc-bin`, Arch's official `pandoc-cli`, and the old `pandoc` name.
    # Prefer `pandoc-bin` when a configured repo provides it so a newer
    # upstream binary is not replaced by the older official build.
    for candidate in pandoc-bin pandoc-cli pandoc; do
        if pacman -Qq "$candidate" >/dev/null 2>&1; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done

    for candidate in pandoc-bin pandoc-cli pandoc; do
        if pacman -Si "$candidate" >/dev/null 2>&1; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done

    return 1
}

missing_pacman_packages() {
    local package

    for package in "$@"; do
        if ! pacman_target_installed "$package"; then
            printf '%s\n' "$package"
        fi
    done
}

run_cmd() {
    if [[ "$DRY_RUN" == true ]]; then
        printf '+ '
        printf '%q ' "$@"
        printf '\n'
    else
        "$@"
    fi
}

install_pacman_packages() {
    local packages=("$@")
    local package
    local missing=()
    local unknown=()

    mapfile -t missing < <(missing_pacman_packages "${packages[@]}")

    if [[ "${#missing[@]}" -eq 0 ]]; then
        log 'All pacman packages are already installed.'
        return
    fi

    for package in "${missing[@]}"; do
        if ! pacman_target_known "$package"; then
            unknown+=("$package")
        fi
    done

    if [[ "${#unknown[@]}" -gt 0 ]]; then
        log "These packages are not in the current pacman sync databases: ${unknown[*]}"
        die "Refresh the package databases with 'sudo pacman -Syu', then rerun this script."
    fi

    log "Installing pacman packages: ${missing[*]}"
    run_cmd sudo pacman -S --needed "${missing[@]}"
}

mark_pacman_packages_explicit() {
    local package
    local member
    local explicit=()
    local group_members=()

    if [[ "$DRY_RUN" == true ]]; then
        log "Dry run: would mark pacman packages as explicit: $*"
        return
    fi

    for package in "$@"; do
        if pacman -Qq "$package" >/dev/null 2>&1; then
            explicit+=("$package")
            continue
        fi

        mapfile -t group_members < <(pacman -Sgq "$package" 2>/dev/null | sort -u)
        for member in "${group_members[@]}"; do
            if pacman -Qq "$member" >/dev/null 2>&1; then
                explicit+=("$member")
            fi
        done
    done

    if [[ "${#explicit[@]}" -eq 0 ]]; then
        return
    fi

    log "Marking pacman packages as explicitly installed: ${explicit[*]}"
    run_cmd sudo pacman -D --asexplicit "${explicit[@]}"
}

ensure_rust_default_toolchain() {
    if ! command -v rustup >/dev/null 2>&1; then
        log 'rustup is not on PATH yet. Open a new shell if pacman installed it for the first time.'
        return
    fi

    if rustup default >/dev/null 2>&1; then
        return
    fi

    log 'Configuring the stable Rust toolchain.'
    run_cmd rustup default stable
}

install_tauri_driver() {
    if [[ "$INSTALL_TAURI_DRIVER" != true ]]; then
        return
    fi

    if command -v tauri-driver >/dev/null 2>&1; then
        log 'tauri-driver is already installed.'
        return
    fi

    if ! command -v cargo >/dev/null 2>&1; then
        log 'cargo is not on PATH yet. Open a new shell, then run: cargo install tauri-driver --locked'
        return
    fi

    log 'Installing tauri-driver with cargo.'
    run_cmd cargo install tauri-driver --locked
}

verify_commands() {
    local required=(git node npm rustup pandoc xelatex kpsewhich ebook-convert ebook-meta ebook-viewer)
    local command
    local missing=()

    if [[ "$DRY_RUN" == true ]]; then
        log 'Dry run: skipping command verification.'
        return
    fi

    for command in "${required[@]}"; do
        if ! command -v "$command" >/dev/null 2>&1; then
            missing+=("$command")
        fi
    done

    if [[ "${#missing[@]}" -gt 0 ]]; then
        log "These commands are still missing from PATH: ${missing[*]}"
        log 'If packages were just installed, open a new shell and rerun this script.'
        return
    fi

    log 'Core commands are available.'
}

verify_tex_files() {
    local required_files=(scrbook.cls titlesec.sty)
    local file
    local missing=()

    if [[ "$DRY_RUN" == true ]]; then
        log 'Dry run: skipping TeX file verification.'
        return
    fi

    for file in "${required_files[@]}"; do
        if ! kpsewhich "$file" >/dev/null 2>&1; then
            missing+=("$file")
        fi
    done

    if [[ "${#missing[@]}" -gt 0 ]]; then
        log "These TeX files are still missing: ${missing[*]}"
        log 'Install/reinstall texlive-latexrecommended and texlive-latexextra, then rerun this script.'
        return
    fi

    log 'Required TeX files are available.'
}

install_irie_fonts() {
    local script_dir
    local source_dir
    local font_dir="${XDG_DATA_HOME:-$HOME/.local/share}/fonts/iriebook"

    script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
    source_dir="$script_dir/../iriebook/resources/fonts"
    if [[ ! -d "$source_dir" ]]; then
        log "Cover font folder is missing: $source_dir"
        return
    fi

    log "Installing IrieBook cover fonts: Cinzel and Playfair Display SC"
    run_cmd mkdir -p "$font_dir"
    run_cmd install -m644 "$source_dir"/*.ttf "$source_dir"/OFL-*.txt "$font_dir"/
    if command -v fc-cache >/dev/null 2>&1; then
        run_cmd fc-cache -f "$font_dir" >/dev/null
    else
        log 'fc-cache is unavailable; install fontconfig and rerun if DesignCraft cannot see the fonts.'
    fi
}

verify_e2e_commands() {
    local optional=(tauri-driver WebKitWebDriver)
    local command
    local missing=()

    [[ "$INSTALL_E2E" == true ]] || return 0

    if [[ "$DRY_RUN" == true ]]; then
        log 'Dry run: skipping optional E2E command verification.'
        return
    fi

    for command in "${optional[@]}"; do
        if ! command -v "$command" >/dev/null 2>&1; then
            missing+=("$command")
        fi
    done

    if [[ "${#missing[@]}" -gt 0 ]]; then
        log "Optional E2E commands are still missing from PATH: ${missing[*]}"
        log 'On Arch/CachyOS, install webkitgtk-6.0 to provide WebKitWebDriver.'
        return
    fi

    log 'Optional E2E commands are available.'
}

while [[ "$#" -gt 0 ]]; do
    case "$1" in
        --with-e2e)
            INSTALL_E2E=true
            INSTALL_TAURI_DRIVER=true
            ;;
        --with-tauri-driver)
            INSTALL_TAURI_DRIVER=true
            ;;
        --no-aur)
            log 'Note: --no-aur is deprecated; no AUR packages are used anymore.'
            ;;
        --dry-run)
            DRY_RUN=true
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "Unknown option: $1"
            ;;
    esac
    shift
done

if ! command -v pacman >/dev/null 2>&1; then
    die 'This installer is for CachyOS / Arch Linux and requires pacman.'
fi

packages=("${PACMAN_PACKAGES[@]}")

PANDOC_PACKAGE="$(resolve_pandoc_package || true)"
if [[ -n "$PANDOC_PACKAGE" ]] && pacman -Qq "$PANDOC_PACKAGE" >/dev/null 2>&1; then
    # Already installed; include it so the explicit-marking step covers it.
    packages+=("$PANDOC_PACKAGE")
elif ! command -v pandoc >/dev/null 2>&1; then
    if [[ -z "$PANDOC_PACKAGE" ]]; then
        die "Pandoc is not installed and no pandoc package is available in the configured pacman repositories. Install pandoc-cli or pandoc-bin, or refresh the databases with 'sudo pacman -Syu', then rerun this script."
    fi
    packages+=("$PANDOC_PACKAGE")
fi
if [[ "$INSTALL_E2E" == true ]]; then
    packages+=("${E2E_PACMAN_PACKAGES[@]}")
fi

install_pacman_packages "${packages[@]}"
mark_pacman_packages_explicit "${packages[@]}"

ensure_rust_default_toolchain
install_tauri_driver
verify_commands
verify_tex_files
verify_e2e_commands
install_irie_fonts

log 'Dependency install finished. Cool runnings.'
