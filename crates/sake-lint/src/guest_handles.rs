//! ゲストが、ハンドルの値の上の位を記録に出さない検査。
//!
//! Windows が配るハンドルの値の上の位は起動ごとに変わる。記録に出すと、同じ Windows でも照合が時々落ちる
//! (d3d11handle は共有のハンドルを 30 ビットずらした値を出していて、CI の Windows で落ちた)。

use crate::{Repo, Report};

/// ゲストの源が `HANDLE` と宣言した名前。
fn handles(text: &str) -> Vec<&str> {
    text.match_indices("HANDLE ")
        .flat_map(|(at, word)| {
            let after = text.get(at.saturating_add(word.len())..).unwrap_or_default();
            let line = after.split([';', '(', ')', '{']).next().unwrap_or_default();
            line.split(',').filter_map(|one| one.split_whitespace().next())
        })
        .filter(|name| name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .collect()
}

/// ハンドルを数にして右へずらさない。
pub(crate) fn guest_handle_bits(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under("guest/", ".c") {
        let shifts: Vec<String> = handles(text).iter().map(|name| format!("(DWORD){name} >>")).collect();
        for (line, content) in crate::numbered(text) {
            if shifts.iter().any(|shift| content.contains(shift.as_str())) {
                report.add(path, line, "ハンドルの値の上の位は起動ごとに変わる。立っているかなど、変わらないことだけを出す");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::tests::found;

    #[test]
    fn a_shifted_handle_is_found() {
        let guest = "static void f(void) {\n    HANDLE shared = 0, again = 0;\n    put((DWORD)again >> 30);\n    put((DWORD)shared & 3);\n}\n";
        assert_eq!(found("guest-handle-bits", &[("guest/a.c", guest)]), ["guest/a.c:3"]);
    }
}
