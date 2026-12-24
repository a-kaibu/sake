//! ドライブの種類 (kernel32 の `GetDriveTypeA`・`GetDriveTypeW`)。sake の機械のドライブは C: だけで、固定のドライブ
//! ([`crate::win::kernel32::volume`])。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::Chars;

use super::place::{Place, Target, look};

/// ドライブの種類の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetDriveTypeA", typed get_drive_type_a),
    api!(Kernel32, "GetDriveTypeW", typed get_drive_type_w),
];

/// DRIVE_NO_ROOT_DIR (根でない、または無いドライブ)。
const DRIVE_NO_ROOT_DIR: u32 = 1;
/// DRIVE_FIXED (sake の C: は固定のドライブ)。
const DRIVE_FIXED: u32 = 3;

/// 名前の指すもの `place` の種類と、書く最後のエラー (無ければ変えない)。
///
/// # 契約
/// - 後: 根の形か区切りで終わる名前で、根・在るディレクトリ・在るファイルを指せば DRIVE_FIXED、他は DRIVE_NO_ROOT_DIR。根でないディレクトリだけは ERROR_NOT_A_REPARSE_POINT を書く @kani(drive_root_forms) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(Place) -> (u32{v: v == 1 || v == 3}, Option<WinError>))]
pub(super) const fn drive_type(place: Place) -> (u32, Option<WinError>) {
    match (place.closed, place.target) {
        (true, Target::Root | Target::File) => (DRIVE_FIXED, None),
        (true, Target::Directory) => (DRIVE_FIXED, Some(WinError::NOT_A_REPARSE_POINT)),
        (false, _) | (true, Target::Empty | Target::OtherDrive | Target::Device | Target::Invalid | Target::NoFile | Target::NoPath) => (DRIVE_NO_ROOT_DIR, None),
    }
}

/// A 版か W 版の GetDriveType。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: [`drive_type`] の種類と最後のエラー (NULL の名前は現在のドライブ) @test(sake::guests trialmisc::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, Va) -> Result<Reply, End>)]
fn get_drive_type(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, root: Va) -> Result<Reply, End> {
    let place = match look(ctx, api, root, chars)? {
        Ok(place) => place,
        Err(reply) => return Ok(reply),
    };
    match drive_type(place) {
        (kind, Some(error)) => ctx.fail(error, kind),
        (kind, None) => Ok(Reply::Return(kind)),
    }
}

/// # 契約
/// - 拒む: `get_drive_type` の拒むもの
/// - 後: `get_drive_type` の答え (名前は既定の ANSI コードページ) @test(sake::guests trialmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_drive_type` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_drive_type_a(ctx: &mut Ctx<'_, '_, Kernel32>, (root,): (Va,)) -> Result<Reply, End> {
    get_drive_type(ctx, "GetDriveTypeA", Chars::Ansi, root)
}

/// # 契約
/// - 拒む: `get_drive_type` の拒むもの
/// - 後: `get_drive_type` の答え (名前は UTF-16) @test(sake::guests volinfo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `get_drive_type` の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va,)) -> Result<Reply, End>)]
fn get_drive_type_w(ctx: &mut Ctx<'_, '_, Kernel32>, (root,): (Va,)) -> Result<Reply, End> {
    get_drive_type(ctx, "GetDriveTypeW", Chars::Wide, root)
}
