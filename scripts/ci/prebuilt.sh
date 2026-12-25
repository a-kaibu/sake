# 配布の実行ファイルを入れる (cargo install でソースから作ると 1〜数分かかる)。source して使う。書庫 (tar.gz か zip) と
# 中身の両方のハッシュを確かめ、入れた先を GITHUB_PATH に足す。
# shellcheck shell=bash

# $1 名前、$2 URL、$3 書庫の SHA-256、$4 実行ファイルの SHA-256、$5 書庫の中の道筋 (無ければ名前と同じ)。
install_prebuilt() {
  local name="$1" url="$2" archive_sha="$3" binary_sha="$4" inside="${5:-$1}"
  local bin="${CARGO_HOME:-$HOME/.cargo}/bin" temp
  if ! test -x "$bin/$name" || ! printf '%s  %s\n' "$binary_sha" "$bin/$name" | sha256sum --check --status; then
    temp=$(mktemp -d "${RUNNER_TEMP:-/tmp}/$name.XXXXXX")
    curl --fail --silent --show-error --location --retry 2 --max-time 60 -o "$temp/archive" "$url"
    printf '%s  %s\n' "$archive_sha" "$temp/archive" | sha256sum --check --status
    case "$url" in
      *.zip) unzip -p "$temp/archive" "$inside" > "$temp/$name" ;;
      *) tar -xOzf "$temp/archive" "$inside" > "$temp/$name" ;;
    esac
    printf '%s  %s\n' "$binary_sha" "$temp/$name" | sha256sum --check --status
    install -D -m 0755 "$temp/$name" "$bin/$name"
    rm -rf -- "$temp"
  fi
  if [[ -n "${GITHUB_PATH:-}" ]]; then
    printf '%s\n' "$bin" >> "$GITHUB_PATH"
  fi
}
