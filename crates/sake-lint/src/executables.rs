//! 規則 `no-executables`: 作業木に実行ファイルを置かない (作ったものは target/ の下だけに書く)。
//!
//! ゲストの実行ファイルを書き出す `sake-guest` に選択肢のつもりで `--help` を渡すと、その名前のディレクトリに
//! 393 個の実行ファイルができ、`git add -A` で枝に入った (PR #179)。CI は flux のジョブが、`-` で始まるパスを cp に
//! 渡して初めて落ちた。`sake-guest` は `-` で始まる書き出し先を断り、この規則が他の道から入ったものも中身で見つける。

use crate::{Repo, Report, Rule};

/// 実行ファイルの初めのバイト: PE (MZ)、ELF、Wasm。
const MAGICS: [&[u8]; 3] = [b"MZ", b"\x7FELF", b"\0asm"];

/// 中身が実行ファイルか。
pub(crate) fn is_executable(bytes: &[u8]) -> bool {
    MAGICS.iter().any(|magic| bytes.starts_with(magic))
}

/// 作業木に実行ファイルが無い。
fn no_executables(repo: &Repo, report: &mut Report) {
    for path in &repo.executables {
        report.add(path, 1, "実行ファイルを作業木に置いている (作ったものは target/ の下に書き、リポジトリに入れない)");
    }
}

/// 規則 no-executables と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "no-executables",
    kind: crate::Kind::Structure,
    about: "作業木に実行ファイル (PE・ELF・Wasm) を置かない。作ったものは target/ の下だけに書く",
    check: no_executables,
    breaks: &[|repo| repo.executables.push("--help/abort.exe".to_owned())],
};

#[cfg(test)]
mod tests {
    use super::is_executable;

    #[test]
    fn executables_are_found_by_their_contents() {
        assert!([&b"MZ\x90\0\xFF"[..], b"\x7FELF\x02\xFF", b"\0asm\x01\xFF"].into_iter().all(is_executable));
        assert!(![&b"BM\xFF"[..], b"", b"M", b"\x89PNG"].into_iter().any(is_executable));
    }
}
