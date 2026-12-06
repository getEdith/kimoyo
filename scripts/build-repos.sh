#!/usr/bin/env bash
set -euo pipefail

packages="$(cd "${1:?usage: scripts/build-repos.sh <packages-dir> <out-dir> <base-url>}" && pwd)"
out="${2:?usage: scripts/build-repos.sh <packages-dir> <out-dir> <base-url>}"
base="${3:?usage: scripts/build-repos.sh <packages-dir> <out-dir> <base-url>}"
root="$(cd "$(dirname "$0")/.." && pwd)"
apk_key="${KIMOYO_APK_KEY_FILE:?set KIMOYO_APK_KEY_FILE to the Alpine RSA private key}"
fingerprint="$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1 == "fpr" { print $10; exit }')"
published="$(gpg --batch --with-colons --show-keys "$root/packaging/keys/kimoyo.asc" | awk -F: '$1 == "fpr" { print $10; exit }')"
if [ -z "$fingerprint" ]; then
  echo "build-repos: no secret key in the gpg keyring" >&2
  exit 1
fi
if [ "${KIMOYO_ALLOW_TEST_KEY:-}" != 1 ] && [ "$fingerprint" != "$published" ]; then
  echo "build-repos: the signing key $fingerprint is not packaging/keys/kimoyo.asc ($published)" >&2
  exit 1
fi
mkdir -p "$out"
out="$(cd "$out" && pwd)"
sign() {
  gpg --batch --yes --local-user "$fingerprint" "$@"
}
version="$(dpkg-deb --field "$packages/kimoyo-x86_64.deb" Version)"
version="${version%-*}"

apt="$out/apt"
mkdir -p "$apt/pool/main/k/kimoyo"
cp "$packages/kimoyo-x86_64.deb" "$apt/pool/main/k/kimoyo/kimoyo_${version}-1_amd64.deb"
cp "$packages/kimoyo-aarch64.deb" "$apt/pool/main/k/kimoyo/kimoyo_${version}-1_arm64.deb"
for arch in amd64 arm64; do
  dir="dists/stable/main/binary-$arch"
  mkdir -p "$apt/$dir"
  (cd "$apt" && dpkg-scanpackages --arch "$arch" pool /dev/null >"$dir/Packages" && gzip -9 -n -k "$dir/Packages")
done
(
  cd "$apt"
  apt-ftparchive \
    -o APT::FTPArchive::Release::Origin=Kimoyo \
    -o APT::FTPArchive::Release::Label=Kimoyo \
    -o APT::FTPArchive::Release::Suite=stable \
    -o APT::FTPArchive::Release::Codename=stable \
    -o APT::FTPArchive::Release::Architectures="amd64 arm64" \
    -o APT::FTPArchive::Release::Components=main \
    -o APT::FTPArchive::Release::Description="Kimoyo packages" \
    release dists/stable >dists/stable/Release
  sign --armor --detach-sign --output dists/stable/Release.gpg dists/stable/Release
  sign --armor --clearsign --output dists/stable/InRelease dists/stable/Release
)
gpg --batch --armor --export "$fingerprint" >"$apt/kimoyo.asc"

rpm="$out/rpm"
mkdir -p "$rpm"
cp "$packages/kimoyo-x86_64.rpm" "$rpm/kimoyo-$version-1.x86_64.rpm"
cp "$packages/kimoyo-aarch64.rpm" "$rpm/kimoyo-$version-1.aarch64.rpm"
createrepo_c --quiet "$rpm"
sign --armor --detach-sign --output "$rpm/repodata/repomd.xml.asc" "$rpm/repodata/repomd.xml"
cp "$apt/kimoyo.asc" "$rpm/kimoyo.asc"
sed "s|@BASE@|$base|g" "$root/packaging/kimoyo.repo" >"$rpm/kimoyo.repo"

apk="$out/apk"
for arch in x86_64 aarch64; do
  mkdir -p "$apk/$arch"
  cp "$packages/kimoyo-$arch.apk" "$apk/$arch/kimoyo-$version-r1.apk"
done
cp "$apk_key" "$out/.apk-signing-key"
openssl rsa -in "$apk_key" -pubout -out "$apk/kimoyo.rsa.pub" 2>/dev/null
if [ "${KIMOYO_ALLOW_TEST_KEY:-}" != 1 ] && ! cmp -s "$apk/kimoyo.rsa.pub" "$root/packaging/keys/kimoyo.rsa.pub"; then
  echo "build-repos: the Alpine key does not match packaging/keys/kimoyo.rsa.pub" >&2
  exit 1
fi
docker run --rm -v "$out:/repo" alpine:latest sh -euc '
  apk add -q abuild
  mv /repo/.apk-signing-key /tmp/kimoyo.rsa
  cp /repo/apk/kimoyo.rsa.pub /etc/apk/keys/kimoyo.rsa.pub
  for arch in x86_64 aarch64; do
    cd /repo/apk/$arch
    apk index -q -o APKINDEX.tar.gz ./*.apk
    abuild-sign -q -k /tmp/kimoyo.rsa -p kimoyo.rsa.pub APKINDEX.tar.gz
  done
  chown -R '"$(id -u):$(id -g)"' /repo/apk
'
rm -f "$out/.apk-signing-key"
find "$out" -type f | sort
