//! 公開のリポジトリに置いてはならないもの: 測った人と機械を指す文字、伏せ字で壊れた記録、作ったバイナリ。

use crate::{Repo, Report};

/// 実行ファイルと書庫の初めのバイト: PE、ELF、Wasm、zip (whl・jar も)、gzip。
const MAGICS: [&[u8]; 5] = [b"MZ", b"\x7FELF", b"\0asm", b"PK\x03\x04", b"\x1F\x8B"];

/// 中身が実行ファイルか書庫か。
pub(crate) fn is_artifact(bytes: &[u8]) -> bool {
    MAGICS.iter().any(|magic| bytes.starts_with(magic))
}

/// 利用者のフォルダの道筋 (小文字)。ゲストは `\` を、そのまま・二つ重ねて・番号で書く。
const HOMES: [&str; 4] = [r"c:\users\", r"c:\\users\\", r"c:\u005cusers", "c:/users/"];

/// GitHub Actions のログの伏せ字。
const MASK: &str = "***";

/// 伏せ字でない並び: URL の文字の格子のゲストが、入れた文字と同じ所に書く `*`。
const SWEPT: [&str; 3] = ["file:***", "http:***", "http://***"];

/// 測った機械の基板を指す番号 (`SUBSYS_` と 16 進 8 桁) があるか。
fn names_a_board(line: &str) -> bool {
    line.split("SUBSYS_").skip(1).any(|rest| rest.bytes().take_while(u8::is_ascii_hexdigit).count() >= 8)
}

/// ログの伏せ字があるか。
fn masked(line: &str) -> bool {
    SWEPT.iter().fold(line.to_owned(), |rest, swept| rest.replace(swept, "")).contains(MASK)
}

/// 実機の出力の写しか。
fn measured(path: &str) -> bool {
    path.starts_with("guest/") && (path.ends_with("golden") || path.ends_with("ja.txt"))
}

/// 公開してはならないものが無い。
pub(crate) fn public_repository(repo: &Repo, report: &mut Report) {
    for path in &repo.artifacts {
        report.add(path, 1, "実行ファイルか書庫を置いている。作ったものは target/ の下だけに書く");
    }
    for (path, text) in repo.under("", "").filter(|(path, _)| !path.starts_with("crates/sake-lint/")) {
        let measured = measured(path);
        for (line, content) in crate::numbered(text) {
            if names_a_board(content) {
                report.add(path, line, "測った機械の装置の番号 (SUBSYS_) がある");
            }
            if measured && HOMES.iter().any(|home| content.to_ascii_lowercase().contains(home)) {
                report.add(path, line, "利用者のフォルダの道筋が実機の出力に混ざっている。ゲストで除いて測り直す");
            }
            if measured && masked(content) {
                report.add(path, line, "CI のログの伏せ字が実機の出力に混ざっている。元の出力から写し直す");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_artifact;
    use crate::tests::{found, found_in, sample};

    #[test]
    fn people_machines_and_masks_are_found_in_measured_output() {
        let golden = "path=C:\\Users\\someone\\a.ttf\r\npath=c:\\u005cUsers\r\nurl=***@host\r\nurl=http://***\r\nid=SUBSYS_9ABCDEF0\r\nid=SUBSYS_12\r\n";
        assert_eq!(found("public-repository", &[("guest/a.golden", golden)]), ["guest/a.golden:1", "guest/a.golden:2", "guest/a.golden:3", "guest/a.golden:5"]);
        assert_eq!(found("public-repository", &[("docs/a.md", golden)]), ["docs/a.md:5"]);
    }

    #[test]
    fn built_files_are_found_by_their_contents() {
        assert!([&b"MZ\x90\0\xFF"[..], b"\x7FELF\x02\xFF", b"\0asm\x01\xFF", b"PK\x03\x04\x14\xFF", b"\x1F\x8B\x08\xFF"].into_iter().all(is_artifact));
        assert!(![&b"BM\xFF"[..], b"", b"M", b"PK", b"\x89PNG"].into_iter().any(is_artifact));
        let mut repo = sample(&[]);
        repo.artifacts.push("a.exe".to_owned());
        assert_eq!(found_in("public-repository", &repo), ["a.exe:1"]);
    }
}
