#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

VERSION=""
FLAVOR=""
BINARY="${REPO_ROOT}/target/release/atelier-app"
OUT_DIR="${REPO_ROOT}/dist"
SIGN_IDENTITY="-"

while [[ $# -gt 0 ]]; do
    case "$1" in
        --version) VERSION="$2"; shift 2 ;;
        --flavor) FLAVOR="$2"; shift 2 ;;
        --binary) BINARY="$2"; shift 2 ;;
        --out-dir) OUT_DIR="$2"; shift 2 ;;
        --sign-identity) SIGN_IDENTITY="$2"; shift 2 ;;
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
BASE_NAME="rpg-atelier-${VERSION}${SUFFIX}-macos-aarch64"
WORK_DIR="$(mktemp -d)"
trap 'rm -rf "${WORK_DIR}"' EXIT

ICONSET="${WORK_DIR}/AppIcon.iconset"
mkdir -p "${ICONSET}"
SRC_PNG="${REPO_ROOT}/packaging/icons/rpg-atelier.png"

sips -z 16 16     "${SRC_PNG}" --out "${ICONSET}/icon_16x16.png" >/dev/null
sips -z 32 32     "${SRC_PNG}" --out "${ICONSET}/icon_16x16@2x.png" >/dev/null
sips -z 32 32     "${SRC_PNG}" --out "${ICONSET}/icon_32x32.png" >/dev/null
sips -z 64 64     "${SRC_PNG}" --out "${ICONSET}/icon_32x32@2x.png" >/dev/null
sips -z 128 128   "${SRC_PNG}" --out "${ICONSET}/icon_128x128.png" >/dev/null
sips -z 256 256   "${SRC_PNG}" --out "${ICONSET}/icon_128x128@2x.png" >/dev/null
sips -z 256 256   "${SRC_PNG}" --out "${ICONSET}/icon_256x256.png" >/dev/null
sips -z 512 512   "${SRC_PNG}" --out "${ICONSET}/icon_256x256@2x.png" >/dev/null
sips -z 512 512   "${SRC_PNG}" --out "${ICONSET}/icon_512x512.png" >/dev/null
sips -z 1024 1024 "${SRC_PNG}" --out "${ICONSET}/icon_512x512@2x.png" >/dev/null

ICNS_PATH="${WORK_DIR}/AppIcon.icns"
iconutil -c icns "${ICONSET}" -o "${ICNS_PATH}"

APP_STAGE="${WORK_DIR}/app"
APP_BUNDLE="${APP_STAGE}/RPG Atelier.app"
mkdir -p "${APP_BUNDLE}/Contents/MacOS" "${APP_BUNDLE}/Contents/Resources"
cp "${BINARY}" "${APP_BUNDLE}/Contents/MacOS/atelier-app"
chmod +x "${APP_BUNDLE}/Contents/MacOS/atelier-app"
cp "${ICNS_PATH}" "${APP_BUNDLE}/Contents/Resources/AppIcon.icns"
sed "s/@VERSION@/${VERSION}/g" "${REPO_ROOT}/packaging/macos/Info.plist.template" > "${APP_BUNDLE}/Contents/Info.plist"

if [[ "${SIGN_IDENTITY}" != "none" ]]; then
    codesign --force --deep --sign "${SIGN_IDENTITY}" "${APP_BUNDLE}"
fi

TAR_PATH="${OUT_DIR}/${BASE_NAME}.tar.gz"
tar -C "${APP_STAGE}" -czf "${TAR_PATH}" "RPG Atelier.app"

DMG_STAGE="${WORK_DIR}/dmg"
mkdir -p "${DMG_STAGE}"
cp -R "${APP_BUNDLE}" "${DMG_STAGE}/RPG Atelier.app"
ln -s /Applications "${DMG_STAGE}/Applications"

DMG_PATH="${OUT_DIR}/${BASE_NAME}.dmg"
rm -f "${DMG_PATH}"
hdiutil create -volname "RPG Atelier" -srcfolder "${DMG_STAGE}" -ov -format UDZO "${DMG_PATH}" >/dev/null

CHECKSUM_FILE="${OUT_DIR}/SHA256SUMS-macos-aarch64.txt"
(
    cd "${OUT_DIR}"
    shasum -a 256 "$(basename "${TAR_PATH}")" "$(basename "${DMG_PATH}")" > "${CHECKSUM_FILE}"
)

echo "Packaged:"
echo "  ${TAR_PATH}"
echo "  ${DMG_PATH}"
echo "  ${CHECKSUM_FILE}"
