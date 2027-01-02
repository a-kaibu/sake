//! Windows 実機で測った表 (guest/) から、この crate が `include!` する表を `OUT_DIR` に作る。1252 の似た文字の表
//! (`bestfit_table.rs`、build/bestfit.rs、guest/bestfit.golden) と、並べ方の重み ([`sortkey`](src/sortkey.rs)) である。
//!
//! 932 の変換の表 (`cp932_table.rs`) とコードページの表 (`pages_table.rs`、build/cp932.rs) は guest/cp932.golden、
//! ASCII の文字の重みの表 (`sortkey_table.rs`) は guest/sortkey.golden、日本語の 2 バイトの文字の表 (`sortkey_japanese_table.rs`)
//! は guest/sortkeyja.ja-golden、932 の一つだけのバイトのキーの表 (`sortkey_lone_table.rs`) は guest/lonebyte.ja-golden、
//! 932 の ASCII でない文字の主の重みの表 (`sortkey932_table.rs`) は guest/sortkey932.txt (808 の日本語の Windows) から作る。
//!
//! 文字の種類と大文字・小文字の写しの表 (`ctype_table.rs`、build/ctype.rs) は guest/ctype.golden と guest/casemap.golden、地域の名前と
//! 値の表 (build/localenames.rs) は guest/localesex.golden・guest/sysq.golden など、地域の番号の表と 8.3 の名前の OEM の大文字の表 (build/localeids.rs) は
//! guest/localetab.golden などから作る。

#[path = "build/bestfit.rs"]
mod bestfit;
#[path = "build/cp932.rs"]
mod cp932;
#[path = "build/ctype.rs"]
mod ctype;
#[path = "build/localeids.rs"]
mod localeids;
#[path = "build/localenames.rs"]
mod localenames;
#[path = "build/sortkey.rs"]
mod sortkey;

use std::path::Path;

use sake_tablegen::{Done, emit, pair};

/// 地域の名前・並べ方の違う地域・既定の地域・番号・別の書き方・OEM の大文字の表。
fn locale_tables(guest: &Path, out: &Path) -> Done {
    emit(out, &guest.join("localesex.golden"), "locale_names_table.rs", localenames::generate)?;
    emit(out, &guest.join("localealt.golden"), "locale_alternates_table.rs", localenames::alternates)?;
    emit(out, &guest.join("sysq.golden"), "locale_neutrals_table.rs", localenames::neutrals)?;
    emit(out, &guest.join("localedef.golden"), "locale_defaults_table.rs", localenames::defaults)?;
    emit(out, &guest.join("localetab.golden"), "locale_ids_table.rs", localeids::generate)?;
    emit(out, &guest.join("localeids.golden"), "oem_upper_table.rs", localeids::oem_upper)?;
    pair(guest, out, ["localeform.golden", "localetab.golden"], "locale_alias_table.rs", localeids::aliases)
}

fn main() -> Done {
    let (guest, out) = sake_tablegen::places()?;
    let (guest, out) = (guest.as_path(), out.as_path());
    emit(out, &guest.join("bestfit.golden"), "bestfit_table.rs", bestfit::generate)?;
    emit(out, &guest.join("sortkey.golden"), "sortkey_table.rs", sortkey::generate)?;
    emit(out, &guest.join("sortkeyja.ja-golden"), "sortkey_japanese_table.rs", sortkey::japanese)?;
    emit(out, &guest.join("lonebyte.ja-golden"), "sortkey_lone_table.rs", sortkey::lone)?;
    emit(out, &guest.join("sortkey932.txt"), "sortkey932_table.rs", sortkey::generate_932)?;
    emit(out, &guest.join("cp932.golden"), "cp932_table.rs", cp932::generate)?;
    emit(out, &guest.join("cp932.golden"), "pages_table.rs", cp932::pages)?;
    pair(guest, out, ["ctype.golden", "casemap.golden"], "ctype_table.rs", ctype::generate)?;
    locale_tables(guest, out)
}
