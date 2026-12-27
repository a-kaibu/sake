//! コモンコントロールの初期化 (comctl32 の `InitCommonControls`・`InitCommonControlsEx`)。
//!
//! Windows 実機 (comctl32 5.82、guest/commctl.golden) で測った決まり:
//! - `InitCommonControls` は何もしない (最後のエラーも変えない)。
//! - `InitCommonControlsEx` は大きさが 8 でなければ FALSE。種類のビット 14 から 30 のどれかがあれば FALSE
//!   (ICC_STANDARD_CLASSES・ICC_LINK_CLASS など comctl32 6 の種類)。他は TRUE で、ビット 0 から 7 の種類を
//!   二度目に登録すると (クラスが既にあるので) 最後のエラーが ERROR_CLASS_ALREADY_EXISTS になる。
//!   どの失敗も最後のエラーを変えない。

use sake_comctl32_core::init::{Decision, decide};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::cases::Comctl32Case;
use crate::Comctl32;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::Reply;
use sake::win::dllversion::{self, DllVersion};

/// コモンコントロールの初期化の関数。
pub static APIS: [Api; 3] = [
    api!(Comctl32, "DllGetVersion", dll_get_version),
    api!(Comctl32, "InitCommonControls", init_common_controls),
    api!(Comctl32, "InitCommonControlsEx", portable init_common_controls_ex, loads Unmeasured),
];

/// comctl32.dll の版 (808 の Windows 11 の、5.82 の方)。
const VERSION: DllVersion = DllVersion { file: [5, 82, 0x295A, 0x2149], platform: 2 };


/// # 契約
/// - 拒む: なし
/// - 後: 何もしない (最後のエラーも変えない) @test(sake::guests commctl::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
const fn init_common_controls(_: &mut Ctx<'_, '_, Comctl32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 構造を読めなければアクセス違反の例外。ビット 8 から 13 の二度目の登録 (Windows で測っていない) は `Unsupported`、最後のエラーを書けなければ `End`
/// - 後: 大きさが 8 でないか、ビット 14 から 30 があれば FALSE。他は種類を登録して TRUE。ビット 0 から 7 の二度目の登録なら最後のエラーを ERROR_CLASS_ALREADY_EXISTS にする。他は最後のエラーを変えない @test(sake::guests commctl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
fn init_common_controls_ex(ctx: &mut Ctx<'_, '_, Comctl32>, (init,): (Va,)) -> Result<Reply, End> {
    let [size, classes] = match ctx.read_or_raise::<[u32; 2]>(init)? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    match decide(size, classes, super::needs::registered(ctx)) {
        Decision::Refuse => return Ok(Reply::Return(FALSE)),
        Decision::Unmeasured => return Err(unsupported("InitCommonControlsEx", Comctl32Case::RepeatedLaterClasses)),
        Decision::Register { registered, again } => {
            super::needs::register(ctx, registered);
            if again {
                ctx.set_last_error(WinError::CLASS_ALREADY_EXISTS)?;
            }
        }
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`dllversion::answer`] の拒むもの
/// - 後: 版 [`VERSION`] の [`dllversion::answer`] @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`dllversion::answer`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (Va,)) -> Result<Reply, End>)]
fn dll_get_version(ctx: &mut Ctx<'_, '_, Comctl32>, (info,): (Va,)) -> Result<Reply, End> {
    dllversion::answer(ctx, info, VERSION)
}
