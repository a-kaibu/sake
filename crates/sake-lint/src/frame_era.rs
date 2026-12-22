//! 規則 `frame-era`: 枠の太さは、実行ファイルの求める Windows の版を通してだけ決める。
//!
//! Windows は、サブシステムの版が 6.0 より古い実行ファイルに細い枠を見せる。sake は版を見ずに 6.0 の太さだけを使い、体験版 0e23 の
//! クライアントが 10 ドット狭くなった (照合用のゲストは全て版 6.0 で作られていて、気付けなかった)。枠の太さの値
//! (SM_CXFRAME・SM_CXFIXEDFRAME・SM_CXPADDEDBORDER) は user32/frame/era.rs の `FrameEra` だけが読む。題名の欄までの高さと縁の幅を
//! 自分の定数 (WindowFromPoint が持っていた CAPTION と EDGE) で書くのも同じ誤りなので、user32/frame.rs の外では名付けさせず、
//! `captioned_insets` を通させる。版の違うゲストは、
//! `<元の名前>400.c` が元の .c を取り込み、guest/guests.toml の `windows` が 4.0 である。片方だけでは同じ版を二度確かめるだけになる。

use crate::{Repo, Report, Rule};

/// 枠の太さを決める所。
const ERA: &str = "crates/sake/src/win/user32/frame/era.rs";
/// その証明 (値を照らすだけ)。
const PROOFS: &str = "crates/sake/src/win/user32/frame/once/proofs.rs";
/// 枠の太さの値の名前。
const VALUES: [&str; 3] = ["SM_CXFRAME", "SM_CXFIXEDFRAME", "SM_CXPADDEDBORDER"];
/// 枠の幅を渡す所。
const FRAME: &str = "crates/sake/src/win/user32/frame.rs";
/// 枠の幅を自分で決める定数の宣言。
const OWN_WIDTHS: [&str; 2] = ["const CAPTION: i32", "const EDGE: i32 = 8;"];
/// 古い版で作るゲストの名前の終わり。
const OLD: &str = "400";
/// 古い版で作るゲストの欄。
const OLD_VERSION: &str = "windows = \"4.0\"";

/// guest/guests.toml の一つずつのゲストの、行番号 (1 から)・名前・`windows = "4.0"` の有無。
fn guests(text: &str) -> Vec<(usize, &str, bool)> {
    let mut found: Vec<(usize, &str, bool)> = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if let Some(name) = line.strip_prefix("name = \"").and_then(|rest| rest.strip_suffix('"')) {
            found.push((at.saturating_add(1), name, false));
        } else if line == OLD_VERSION && let Some(last) = found.last_mut() {
            last.2 = true;
        }
    }
    found
}

/// 枠の太さの値を読むのは `FrameEra` だけで、`<元の名前>400` のゲストは元の中身を版 4.0 で作る。
fn frame_era(repo: &Repo, report: &mut Report) {
    for value in VALUES {
        repo.forbid(report, "crates/sake/src/", &[ERA, PROOFS], value, "枠の太さの値を直に読んでいる: 実行ファイルの求める Windows の版で変わるので、frame::FrameEra を通す");
    }
    for width in OWN_WIDTHS {
        repo.forbid(report, "crates/sake/src/win/user32/", &[FRAME], width, "枠の幅を自分の定数で決めている: 実行ファイルの求める Windows の版で変わるので、frame::captioned_insets か frame::insets を通す");
    }
    let mut old = 0usize;
    for (line, name, version) in guests(repo.text(crate::guests::GUESTS_TOML)) {
        let taken = name.strip_suffix(OLD).is_some_and(|base| repo.text(&format!("guest/{name}.c")).contains(&format!("#include \"{base}.c\"")));
        old = old.saturating_add(usize::from(taken && version));
        if taken != version {
            report.add(crate::guests::GUESTS_TOML, line, format!("{name}: 元の .c を取り込む <元の名前>400 と {OLD_VERSION} は揃える (片方だけでは版の違いを確かめない)"));
        }
    }
    if old == 0 {
        report.add(crate::guests::GUESTS_TOML, 1, "求める Windows の版 4.0 で作るゲストが一つも無い (枠の太さを Windows と照らせない)");
    }
}

/// 自己試験: 枠の幅を版を見ずに決める。
fn thickness_without_the_version(repo: &mut Repo) {
    repo.edit("crates/sake/src/win/user32/frame.rs", |text| text.replacen("FrameEra::dialog()", "SM_CXFIXEDFRAME", 1));
}

/// 自己試験: WindowFromPoint が題名の欄までの高さを自分の定数で持つ。
fn own_caption_height(repo: &mut Repo) {
    repo.append("crates/sake/src/win/user32/frompoint.rs", "/// 上の縁と題名の欄の高さ。\nconst CAPTION: i32 = 31;");
}

/// 自己試験: 古い版で作るはずのゲストの欄を落とす。
fn old_guest_without_its_version(repo: &mut Repo) {
    repo.edit(crate::guests::GUESTS_TOML, |text| text.replacen("windows = \"4.0\"\n", "", 1));
}

/// 自己試験: 古い版で作るゲストを無くす。
fn no_old_guests(repo: &mut Repo) {
    repo.edit(crate::guests::GUESTS_TOML, |text| text.replace("windows = \"4.0\"\n", "").replace("400\"\n", "\"\n"));
}

/// 規則。
pub(crate) const RULE: Rule = Rule {
    id: "frame-era",
    kind: crate::Kind::Structure,
    about: "枠の太さの値 (SM_CXFRAME・SM_CXFIXEDFRAME・SM_CXPADDEDBORDER) は、実行ファイルの求める Windows の版で変わるので user32/frame/era.rs の FrameEra だけが読み、縁の幅と題名の欄までの高さを他の所の定数で持たず、<元の名前>400 のゲストは同じ中身を版 4.0 で作る",
    check: frame_era,
    breaks: &[thickness_without_the_version, own_caption_height, old_guest_without_its_version, no_old_guests],
};
