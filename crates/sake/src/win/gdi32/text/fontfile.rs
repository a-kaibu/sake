//! ファイルのフォントの登録 (gdi32 の `AddFontResourceExA`・`RemoveFontResourceExA`)。
//!
//! Windows 実機 (guest/fontfile.golden) で測った:
//! - 無いファイルの名前は、旗が FR_PRIVATE でも 0 でも、登録は 0 で最後のエラーは ERROR_FILE_NOT_FOUND
//!   (missing.private・missing.public)。外すのも 0 と ERROR_FILE_NOT_FOUND (missing.remove)。
//! - あるファイルの登録はフォントの数を返し (cp932 のカバレッジのある測定フォントは 2)、重ねて登録でき、外すのは
//!   登録の数だけ TRUE を返す (file.*)。sake はゲストのファイルの中身をこの関数の中で読めないので、あるファイルは
//!   Unsupported の `FileFontRegistration` で止める。

#[cfg(kani)]
mod proofs;

use crate::win::cases::Gdi32Case;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::gdi32::Gdi;
use crate::win::gdi32::needs::{FontFile, font_file};
use crate::win::Reply;
use crate::end::End;
use crate::win::ctx::Ctx;

/// ファイルのフォントの関数。
pub static APIS: [Api; 2] = [
    api!(Gdi32, "AddFontResourceExA", add_font_resource_ex_a),
    api!(Gdi32, "RemoveFontResourceExA", remove_font_resource_ex_a),
];

/// プロセスだけの登録 (FR_PRIVATE)。
const FR_PRIVATE: u32 = 0x10;

/// Windows で測った旗 (0 と FR_PRIVATE) と NULL の予約の組か。
///
/// # 契約
/// - 後: 旗が 0 か FR_PRIVATE で、予約が NULL なら真 @kani(gdi_font_file_flags)
///
/// 篩型で絞らない: 旗と予約はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> bool)]
const fn measured_flags(flags: u32, reserved: u32) -> bool {
    (flags == 0 || flags == FR_PRIVATE) && reserved == 0
}

/// 名前のファイルの登録と外すことの共通の前半: 測った旗か確かめ、名前の先を見る。
///
/// # 契約
/// - 拒む: 0 と FR_PRIVATE 以外の旗、NULL でない予約 (Windows で測っていない)、[`font_file`] の拒む名前、あるファイル (中身を読めない) なら `End`
/// - 後: 無いファイルは 0 と ERROR_FILE_NOT_FOUND (guest/fontfile.golden の missing.*)。読めない名前は access violation の答え @test(sake::guests fontfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, u32) -> Result<Reply, End>)]
fn missing_font_file(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, name: u32, flags: u32, reserved: u32) -> Result<Reply, End> {
    if !measured_flags(flags, reserved) {
        return Err(unsupported(api, Gdi32Case::UnmeasuredFontFileFlags));
    }
    match font_file(ctx, api, name)? {
        Err(reply) => Ok(reply),
        Ok(FontFile::Missing) => ctx.fail(WinError::FILE_NOT_FOUND, 0),
        Ok(FontFile::Present) => Err(unsupported(api, Gdi32Case::FileFontRegistration)),
    }
}

/// `AddFontResourceExA(名前, 旗, 予約)`。
///
/// # 契約
/// - 拒む: [`missing_font_file`] の拒むもの
/// - 後: 無いファイルは 0 と ERROR_FILE_NOT_FOUND (guest/fontfile.golden の missing.private・missing.public) @test(sake::guests fontfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn add_font_resource_ex_a(ctx: &mut Ctx<'_, '_, Gdi>, (name, flags, reserved): (u32, u32, u32)) -> Result<Reply, End> {
    missing_font_file(ctx, "AddFontResourceExA", name, flags, reserved)
}

/// `RemoveFontResourceExA(名前, 旗, 予約)`。
///
/// # 契約
/// - 拒む: [`missing_font_file`] の拒むもの
/// - 後: 無いファイルは 0 と ERROR_FILE_NOT_FOUND (guest/fontfile.golden の missing.remove) @test(sake::guests fontfile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn remove_font_resource_ex_a(ctx: &mut Ctx<'_, '_, Gdi>, (name, flags, reserved): (u32, u32, u32)) -> Result<Reply, End> {
    missing_font_file(ctx, "RemoveFontResourceExA", name, flags, reserved)
}
