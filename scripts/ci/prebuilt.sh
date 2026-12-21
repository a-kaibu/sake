# 配布の実行ファイルを入れる (cargo install でソースから作ると 1〜数分かかる)。source して使う。tar と中身の両方のハッシュを
# 確かめ、入れた先を GITHUB_PATH に足す。
# shellcheck shell=bash

# $1 名前 (tar の中の名前と同じ)、$2 URL、$3 tar の SHA-256、$4 実行ファイルの SHA-256。
install_prebuilt() {
  local name="$1" url="$2" archive_sha="$3" binary_sha="$4"
  local bin="${CARGO_HOME:-$HOME/.cargo}/bin" temp
  if ! test -x "$bin/$name" || ! printf '%s  %s\n' "$binary_sha" "$bin/$name" | sha256sum --check --status; then
    temp=$(mktemp -d "${RUNNER_TEMP:-/tmp}/$name.XXXXXX")
    curl --fail --silent --show-error --location --retry 2 --max-time 60 -o "$temp/archive.tar.gz" "$url"
    printf '%s  %s\n' "$archive_sha" "$temp/archive.tar.gz" | sha256sum --check --status
    tar -xOzf "$temp/archive.tar.gz" "$name" > "$temp/$name"
    printf '%s  %s\n' "$binary_sha" "$temp/$name" | sha256sum --check --status
    install -D -m 0755 "$temp/$name" "$bin/$name"
    rm -rf -- "$temp"
  fi
  if [[ -n "${GITHUB_PATH:-}" ]]; then
    printf '%s\n' "$bin" >> "$GITHUB_PATH"
  fi
}
