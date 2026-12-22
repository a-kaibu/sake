//! コモンコントロールの初期化 (comctl32 の `InitCommonControls`・`InitCommonControlsEx`)。
//!
//! Windows 実機 (comctl32 5.82、guest/commctl.golden) で測った決まり:
//! - `InitCommonControls` は何もしない (最後のエラーも変えない)。
//! - `InitCommonControlsEx` は大きさが 8 でなければ FALSE。種類のビット 14 から 30 のどれかがあれば FALSE
//!   (ICC_STANDARD_CLASSES・ICC_LINK_CLASS など comctl32 6 の種類)。他は TRUE で、ビット 0 から 7 の種類を
//!   二度目に登録すると (クラスが既にあるので) 最後のエラーが ERROR_CLASS_ALREADY_EXISTS になる。
//!   どの失敗も最後のエラーを変えない。

use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Comctl32Case;
use crate::win::comctl32::Comctl32;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::Reply;
use crate::win::version::dllversion::{self, DllVersion};

/// コモンコントロールの初期化の関数。
pub static APIS: [Api; 3] = [
    api!(Comctl32, "DllGetVersion", dll_get_version),
    api!(Comctl32, "InitCommonControls", init_common_controls, loads Unmeasured),
    api!(Comctl32, "InitCommonControlsEx", init_common_controls_ex, loads Unmeasured),
];

/// comctl32.dll の版 (808 の Windows 11 の、5.82 の方)。
const VERSION: DllVersion = DllVersion { file: [5, 82, 0x295A, 0x2149], platform: 2 };
/// INITCOMMONCONTROLSEX の大きさ。
const SIZE: u32 = 8;
/// comctl32 5.82 が断る種類のビット (14 から 30)。
const REFUSED: u32 = 0x7FFF_C000;
/// 二度目の登録で最後のエラーを残す種類 (ビット 0 から 7)。
const EARLY: u32 = 0x0000_00FF;
/// 二度目の登録を測っていない種類 (ビット 8 から 13)。
const LATER: u32 = 0x0000_3F00;

/// InitCommonControlsEx の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decision {
    /// FALSE (最後のエラーを変えない)。
    Refuse,
    /// Windows で測っていない二度目の登録。
    Unmeasured,
    /// 登録して TRUE。`again` なら最後のエラーを ERROR_CLASS_ALREADY_EXISTS にする。
    Register {
        /// 登録した後の種類。
        registered: u32,
        /// ビット 0 から 7 の二度目の登録。
        again: bool,
    },
}

/// 大きさ `size`・種類 `classes` の InitCommonControlsEx を、登録済みの種類 `registered` で決める。
///
/// # 契約
/// - 後: 大きさが 8 でないかビット 14 から 30 があれば `Refuse`、ビット 8 から 13 の二度目なら `Unmeasured`、他は種類を足して `Register` (ビット 0 から 7 の二度目なら `again`) @test(sake::guests commctl::the_default_host_matches_windows) @kani(comctl_init_decision)
///
/// 篩型で絞らない: 大きさと種類はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(u32, u32, u32) -> Decision)]
const fn decide(size: u32, classes: u32, registered: u32) -> Decision {
    if size != SIZE || classes & REFUSED != 0 {
        return Decision::Refuse;
    }
    if registered & classes & LATER != 0 {
        return Decision::Unmeasured;
    }
    Decision::Register { registered: registered | classes, again: registered & classes & EARLY != 0 }
}

#[cfg(kani)]
mod proofs;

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
    match decide(size, classes, ctx.dll().registered) {
        Decision::Refuse => return Ok(Reply::Return(FALSE)),
        Decision::Unmeasured => return Err(unsupported("InitCommonControlsEx", Comctl32Case::RepeatedLaterClasses)),
        Decision::Register { registered, again } => {
            ctx.dll_mut().registered = registered;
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
