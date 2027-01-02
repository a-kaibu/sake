//! PR の変更が、前に全てを走らせて緑だった run と同じなら、その結果を使う。main を取り込んだだけの push は、PR の足す変更を
//! 変えないので、流し直さない (直近の push の 12%、2027-01-02)。合流した後の main との組み合わせは、マージ前の手元の確認と main の CI が見る。

/// GitHub の compare は、この数より多いファイルを返さない。
const FILES: usize = 300;
/// 一つのファイルを一行にする。行番号は取り込んだ main の分だけずれるので、塊の見出しを落とす。差分の無いファイル (バイナリ) は中身の番号。
const CHANGES: &str = r#".files[] | [.filename, .status, (if .patch then (.patch | gsub("(?m)^@@[^\n]*"; "@@")) else .sha end)] | @json"#;
/// 前の緑の run の番号と、そのコミット。
const GREEN: &str = r".workflow_runs[] | [.id, .head_sha] | @tsv";
/// 全てを走らせた run だけが持つ、通ったジョブ。下書きの run は Windows の照合だけを走らせて緑になる。
const FULL: &str = r#".jobs[] | select(.name == "lint" and .conclusion == "success") | .id"#;

/// `base` から見た `head` の変更。全ては分からなければ無い。
fn changes(base: &str, head: &str, api: &mut impl FnMut(&str, &str) -> Result<String, String>) -> Result<Option<String>, String> {
    let all = api(&format!("compare/{base}...{head}"), CHANGES)?;
    Ok(Some(all).filter(|all| !all.is_empty() && all.lines().count() < FILES))
}

/// `branch` の、`head` と同じ変更を全て走らせて緑だった run。
pub(super) fn green(branch: &str, base: &str, head: &str, api: &mut impl FnMut(&str, &str) -> Result<String, String>) -> Result<Option<u64>, String> {
    let runs = api(&format!("actions/workflows/ci.yml/runs?branch={branch}&event=pull_request&status=success&per_page=5"), GREEN)?;
    if runs.is_empty() {
        return Ok(None);
    }
    let Some(now) = changes(base, head, api)? else { return Ok(None) };
    for line in runs.lines() {
        let (id, sha) = line.split_once('\t').ok_or_else(|| format!("run の一覧を読めない: {line}"))?;
        let id: u64 = id.parse().map_err(|error| format!("run の番号 {id}: {error}"))?;
        if !api(&format!("actions/runs/{id}/jobs?per_page=100"), FULL)?.is_empty() && changes(base, sha, api)?.as_ref() == Some(&now) {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// run 7 (コミット `old`) を持つ API の偽物。
    fn green_for(lint: &str, old: &str, now: &str) -> Option<u64> {
        let mut api = |path: &str, _: &str| {
            Ok(if path.contains("/runs?") {
                "7\told".to_owned()
            } else if path.ends_with("/jobs?per_page=100") {
                lint.to_owned()
            } else if path.ends_with("...old") {
                old.to_owned()
            } else {
                now.to_owned()
            })
        };
        green("b", "main", "head", &mut api).unwrap()
    }

    #[test]
    fn only_a_full_green_run_of_the_same_changes_is_reused() {
        assert_eq!(green_for("1", "a +x", "a +x"), Some(7));
        assert_eq!(green_for("1", "a +x", "a +y"), None);
        assert_eq!(green_for("", "a +x", "a +x"), None, "下書きの run");
        assert_eq!(green_for("1", "", ""), None, "変更が分からない");
        let many = "f\n".repeat(FILES);
        assert_eq!(green_for("1", &many, &many), None, "全ては返らない");
    }
}
