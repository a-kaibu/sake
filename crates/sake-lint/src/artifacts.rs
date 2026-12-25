//! 規則 `no-artifacts`: 作業木に実行ファイルと書庫を置かない (作ったものは target/ の下だけに書く)。
//!
//! ゲストの実行ファイルを書き出す `sake-guest` に選択肢のつもりで `--help` を渡すと、その名前のディレクトリに
//! 393 個の実行ファイルができ、`git add -A` で枝に入った (PR #179)。CI は flux のジョブが、`-` で始まるパスを cp に
//! 渡して初めて落ちた。`sake-guest` は `-` で始まる書き出し先を断り、この規則が他の道から入ったものも中身で見つける。PR #103 で入った 40 MB の
//! z3 の配布物 (.whl、中身は zip) も同じ誤りだった。

use crate::{Repo, Report, Rule};

/// 実行ファイルと書庫の初めのバイト: PE (MZ)、ELF、Wasm、zip (whl・jar も)、gzip。
const MAGICS: [&[u8]; 5] = [b"MZ", b"\x7FELF", b"\0asm", b"PK\x03\x04", b"\x1F\x8B"];

/// 中身が実行ファイルか書庫か。
pub(crate) fn is_artifact(bytes: &[u8]) -> bool {
    MAGICS.iter().any(|magic| bytes.starts_with(magic))
}

/// 作業木に実行ファイルも書庫も無い。
fn no_artifacts(repo: &Repo, report: &mut Report) {
    for path in &repo.artifacts {
        report.add(path, 1, "実行ファイルか書庫を作業木に置いている (作ったものは target/ の下に書き、リポジトリに入れない)");
    }
}

/// 規則 no-artifacts と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "no-artifacts",
    kind: crate::Kind::Structure,
    about: "作業木に実行ファイル (PE・ELF・Wasm) と書庫 (zip・gzip) を置かない。作ったものは target/ の下だけに書く",
    check: no_artifacts,
    breaks: &[|repo| repo.artifacts.push("--help/abort.exe".to_owned())],
};

#[cfg(test)]
mod tests {
    use super::is_artifact;

    #[test]
    fn artifacts_are_found_by_their_contents() {
        assert!([&b"MZ\x90\0\xFF"[..], b"\x7FELF\x02\xFF", b"\0asm\x01\xFF", b"PK\x03\x04\x14\xFF", b"\x1F\x8B\x08\xFF"].into_iter().all(is_artifact));
        assert!(![&b"BM\xFF"[..], b"", b"M", b"PK", b"\x89PNG"].into_iter().any(is_artifact));
    }
}
