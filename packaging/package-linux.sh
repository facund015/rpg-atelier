#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

VERSION=""
FLAVOR=""
BINARY="${REPO_ROOT}/target/release/atelier-app"
OUT_DIR="${REPO_ROOT}/dist"
DOWNLOAD_APPIMAGETOOL=0

while [[ $# -gt 0 ]]; do
    case "$1" in
        --version) VERSION="$2"; shift 2 ;;
        --flavor) FLAVOR="$2"; shift 2 ;;
        --binary) BINARY="$2"; shift 2 ;;
        --out-dir) OUT_DIR="$2"; shift 2 ;;
        --download-appimagetool) DOWNLOAD_APPIMAGETOOL=1; shift ;;
        *) echo "Unknown argument: $1" >&2; exit 2 ;;
    esac
done

if [[ -z "${VERSION}" ]]; then
    VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${REPO_ROOT}/Cargo.toml" | head -n 1)"
fi
if [[ -z "${VERSION}" ]]; then
    echo "Could not determine version from Cargo.toml" >&2
    exit 1
fi
if [[ ! -x "${BINARY}" ]]; then
    echo "Executable release binary not found: ${BINARY}" >&2
    exit 1
fi

mkdir -p "${OUT_DIR}"
OUT_DIR="$(cd "${OUT_DIR}" && pwd)"

SUFFIX=""
if [[ -n "${FLAVOR}" ]]; then
    SUFFIX="-${FLAVOR}"
fi
BASE_NAME="rpg-atelier-${VERSION}${SUFFIX}-linux-x86_64"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "${WORK_DIR}"' EXIT

# Portable .tar.gz archive
STAGE_DIR="${WORK_DIR}/${BASE_NAME}"
mkdir -p "${STAGE_DIR}"
cp "${BINARY}" "${STAGE_DIR}/atelier-app"
chmod +x "${STAGE_DIR}/atelier-app"
cp "${REPO_ROOT}/packaging/linux/rpg-atelier.desktop" "${STAGE_DIR}/rpg-atelier.desktop"
cp "${REPO_ROOT}/packaging/icons/rpg-atelier.png" "${STAGE_DIR}/rpg-atelier.png"
cp "${REPO_ROOT}/README.md" "${STAGE_DIR}/README.md"
cp "${REPO_ROOT}/LICENSE-MIT" "${STAGE_DIR}/LICENSE-MIT"
cp "${REPO_ROOT}/LICENSE-APACHE" "${STAGE_DIR}/LICENSE-APACHE"

TAR_PATH="${OUT_DIR}/${BASE_NAME}.tar.gz"
tar -C "${WORK_DIR}" -czf "${TAR_PATH}" "${BASE_NAME}"

# AppImage (keeps system GPU, GTK3, and WebKitGTK external for distro compatibility)
APPDIR="${WORK_DIR}/RPG-Atelier.AppDir"
mkdir -p "${APPDIR}/usr/bin" "${APPDIR}/usr/share/applications" "${APPDIR}/usr/share/icons/hicolor/512x512/apps"
cp "${BINARY}" "${APPDIR}/usr/bin/atelier-app"
chmod +x "${APPDIR}/usr/bin/atelier-app"
cp "${REPO_ROOT}/packaging/linux/AppRun" "${APPDIR}/AppRun"
chmod +x "${APPDIR}/AppRun"
cp "${REPO_ROOT}/packaging/linux/rpg-atelier.desktop" "${APPDIR}/rpg-atelier.desktop"
cp "${REPO_ROOT}/packaging/linux/rpg-atelier.desktop" "${APPDIR}/usr/share/applications/rpg-atelier.desktop"
cp "${REPO_ROOT}/packaging/icons/rpg-atelier.png" "${APPDIR}/rpg-atelier.png"
cp "${REPO_ROOT}/packaging/icons/rpg-atelier.png" "${APPDIR}/usr/share/icons/hicolor/512x512/apps/rpg-atelier.png"

APPIMAGETOOL_BIN="${APPIMAGETOOL:-}"
if [[ -z "${APPIMAGETOOL_BIN}" ]]; then
    if command -v appimagetool >/dev/null 2>&1; then
        APPIMAGETOOL_BIN="$(command -v appimagetool)"
    elif [[ "${DOWNLOAD_APPIMAGETOOL}" -eq 1 ]]; then
        APPIMAGETOOL_BIN="${WORK_DIR}/appimagetool-x86_64.AppImage"
        URL="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
        if command -v curl >/dev/null 2>&1; then
            curl -fSL -o "${APPIMAGETOOL_BIN}" "${URL}"
        else
            wget -qO "${APPIMAGETOOL_BIN}" "${URL}"
        fi
        chmod +x "${APPIMAGETOOL_BIN}"
    else
        echo "appimagetool not found; set APPIMAGETOOL or pass --download-appimagetool" >&2
        exit 1
    fi
fi

APPIMAGE_PATH="${OUT_DIR}/${BASE_NAME}.AppImage"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "${APPIMAGETOOL_BIN}" "${APPDIR}" "${APPIMAGE_PATH}"
chmod +x "${APPIMAGE_PATH}"

CHECKSUM_FILE="${OUT_DIR}/SHA256SUMS-linux-x86_64.txt"
(
    cd "${OUT_DIR}"
    sha256sum "$(basename "${TAR_PATH}")" "$(basename "${APPIMAGE_PATH}")" > "${CHECKSUM_FILE}"
)

echo "Packaged:"
echo "  ${TAR_PATH}"
echo "  ${APPIMAGE_PATH}"
echo "  ${CHECKSUM_FILE}"
