//! 規則 `lent-objects`: DirectDraw の関数が既にあるオブジェクトをゲストへ渡すときは、`lend` (参照を一つ増やしてから番地を書く) を通す。
//!
//! 受け取った側は COM の決まりで Release する。番地だけを書くと参照が一つ足りず、付けたままのクリッパなどが先に消える
//! (GetClipper・GetDDInterface・GetDirect3D がこの誤りだった。guest/ddclipfree.golden の found.release)。
//! ここは `write_out` で番地の語 (`&名前.to_le_bytes()`) を書く名前を、作ったばかりのオブジェクトと数の名前に限る。

use crate::{Repo, Report, Rule};

/// DirectDraw と Direct3D 7 の実装。
const DDRAW_DIR: &str = "crates/sake/src/win/ddraw/";
/// 語を書く呼び出し。
const WRITE: &str = "write_out(ctx, ";
/// 番地の語を直に書いてよい、作ったばかりのオブジェクトの名前 (参照の数 1 のまま渡す)。同じ関数が `new_object` を呼ぶか、作る関数の答え。
const CREATED: [&str; 3] = ["addr", "legacy", "front"];
/// オブジェクトでない数の名前。
const SCALARS: [&str; 14] = ["value", "caps", "hwnd", "needed", "total_v", "free_v", "uniqueness", "token", "memory", "total", "dword", "object", "dc.0", "screen"];

/// 行が `write_out` で書く語の名前 (`&名前.to_le_bytes()` の形でなければ無い)。
fn written(line: &str) -> Option<&str> {
    let call = line.split_once(WRITE)?.1;
    let word = call.rsplit_once(".to_le_bytes()")?.0;
    let (_, name) = word.rsplit_once('&')?;
    name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.').then_some(name)
}

/// 既にあるオブジェクトの番地を `lend` を通さずに書いていない。
fn lent_objects(repo: &Repo, report: &mut Report) {
    for (path, text) in repo.under(DDRAW_DIR, ".rs") {
        for (at, line) in text.lines().enumerate() {
            let Some(name) = written(line) else { continue };
            let number = name.starts_with(|c: char| c.is_ascii_digit());
            // `lend` の本体だけは `object` を書く。
            let own = name != "object" || path.ends_with("ddraw/refs.rs");
            if number || own && (CREATED.contains(&name) || SCALARS.contains(&name)) {
                continue;
            }
            report.add(path, at.saturating_add(1), format!("`{name}` の番地を write_out で直に書いている (既にあるオブジェクトは lend で参照を増やして渡す。数なら lent_objects.rs の SCALARS に足す)"));
        }
    }
}

/// 規則 lent-objects と、それが検出しなければならない壊し方。
pub(crate) const RULE: Rule = Rule {
    id: "lent-objects",
    kind: crate::Kind::Structure,
    about: "DirectDraw の関数が既にあるオブジェクトをゲストへ渡すときは lend で参照を一つ増やす (番地だけを書かない)",
    check: lent_objects,
    breaks: &[
        |repo| repo.edit("crates/sake/src/win/ddraw/surface.rs", |text| text.replacen("lend(ctx, API, out.get(), clipper)?;", "write_out(ctx, API, out, &clipper.to_le_bytes())?;", 1)),
        |repo| repo.edit("crates/sake/src/win/ddraw/d3d/device.rs", |text| text.replacen("lend(ctx, API, out.get(), d3d)?;", "write_out(ctx, API, out, &d3d.to_le_bytes())?;", 1)),
        |repo| repo.edit("crates/sake/src/win/ddraw/surface.rs", |text| text.replacen("lend(ctx, API, out.get(), this.0)?;", "let object = this;\n    write_out(ctx, API, out, &object.to_le_bytes())?;", 1)),
    ],
};
