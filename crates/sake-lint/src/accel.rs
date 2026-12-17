//! 資源のアクセラレータの表は (モジュール, 名前) ごとに一つの共有のハンドルで、表の終わりの印は写さない。
//!
//! Windows 実機 (guest/accel.golden) では、同じ表を何度読んでも (名前の大文字と小文字を変えても、モジュールが
//! NULL でも) 同じハンドルが返り、CopyAcceleratorTableA の fVirt に終わりの印 0x80 は残らない。読むたびに新しい
//! ハンドルを作るか、資源の fVirt をそのまま写すと、実機と違う。LoadAcceleratorsA は資源を読む前に共有の表
//! (`accels.loaded`) を引き、`parse` は終わりの印を除く。
//!
//! 意味は試験 `sake::accel accel::the_default_host_matches_windows` が Windows 実機の結果と比べる。

use crate::{Repo, Report, Rule};

/// アクセラレータの表の所。
const ACCEL: &str = "crates/sake/src/win/user/accel.rs";
/// 共有の表を引く行。
const SHARED: &str = "win.user.accels.loaded.get(&(module, key.clone()))";
/// 終わりの印を除く式。
const STRIPPED: &str = "(flags & !LAST).to_le_bytes()";

/// 関数 `name` の本体 (次の `\n}\n` まで)。
pub(crate) fn body<'a>(text: &'a str, name: &str) -> &'a str {
    text.split(&format!("fn {name}(")).nth(1).and_then(|rest| rest.find("\n}").map(|end| &rest[..end])).unwrap_or("")
}

/// LoadAcceleratorsA は資源を読む前に共有の表を引き、parse は終わりの印を除く。
pub fn accel_shared(repo: &Repo, report: &mut Report) {
    let text = repo.text(ACCEL);
    let load = body(text, "load_accelerators_a");
    match (load.find(SHARED), load.find("table_bytes(")) {
        (Some(shared), Some(read)) if shared < read => {}
        _ => report.add(ACCEL, 1, "load_accelerators_a が資源を読む前に共有の表 (accels.loaded) を引いていない (実機は同じ表に同じハンドルを返す)"),
    }
    if !body(text, "parse").contains(STRIPPED) {
        report.add(ACCEL, 1, "parse が fVirt から表の終わりの印 (0x80) を除いていない");
    }
}

/// 自己試験: 読むたびに新しいハンドルを作る。
pub(crate) fn fresh_handles(repo: &mut Repo) {
    repo.edit(ACCEL, |text| text.replacen(SHARED, "None::<&u32>.into_iter().next().map(|_| (module, key.clone()))", 1));
}

/// 自己試験: 終わりの印を残す。
pub(crate) fn mark_kept(repo: &mut Repo) {
    repo.edit(ACCEL, |text| text.replacen(STRIPPED, "flags.to_le_bytes()", 1));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "accel-shared",
    kind: crate::Kind::Pin,
    about: "資源のアクセラレータの表は (モジュール, 名前) ごとの共有のハンドルを先に引き、写す fVirt から終わりの印 0x80 を除く",
    check: accel_shared,
    breaks: &[fresh_handles, mark_kept],
};
