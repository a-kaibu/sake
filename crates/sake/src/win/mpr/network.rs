//! 網の名前 (mpr の `WNetGetUniversalNameA`)。
//!
//! Windows 実機 (guest/krkrpaths.golden) で測った: UNIVERSAL_NAME_INFO_LEVEL で手元のドライブの道筋は、在っても
//! 無くても ERROR_NOT_CONNECTED を返して最後のエラーにも書き、大きさの出力は変えない。

use crate::guest::Va;
use crate::win::args::{InfoClass};
use crate::win::cases::MprCase;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::kernel32::folders::read_name;
use crate::win::ctx::Ctx;
use crate::win::mpr::Mpr;
use crate::win::{Reply};
use crate::end::End;

/// 網の名前の関数。
pub static APIS: [Api; 1] = [
    api!(Mpr, "WNetGetUniversalNameA", typed w_net_get_universal_name_a),
];

/// UNC の名前だけを求める段 (UNIVERSAL_NAME_INFO_LEVEL)。
const UNIVERSAL_NAME_INFO_LEVEL: u32 = 1;

/// # 契約
/// - 拒む: UNIVERSAL_NAME_INFO_LEVEL でない段、`C:\` で始まらない道筋、読めない道筋は `Unsupported`
/// - 後: ERROR_NOT_CONNECTED を返して最後のエラーにも書く。入れ物と大きさの出力は変えない @test(sake::guests krkrpaths::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Mpr>, (Va, InfoClass, Va, Va)) -> Result<Reply, End>)]
fn w_net_get_universal_name_a(ctx: &mut Ctx<'_, '_, Mpr>, (local, level, _buffer, _size): (Va, InfoClass, Va, Va)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "WNetGetUniversalNameA";
    if level.0 != UNIVERSAL_NAME_INFO_LEVEL {
        return Err(unsupported(API, MprCase::OtherNameInfoLevel));
    }
    let Ok(text) = read_name(ctx.process(), ctx.env(), at, API, local.get())? else {
        return Err(unsupported(API, MprCase::UnreadablePath));
    };
    let drive = text.get(..3).is_some_and(|head| head.eq_ignore_ascii_case(b"C:\\"));
    if !drive {
        return Err(unsupported(API, MprCase::PathNotOnDriveCRoot));
    }
    let error = WinError::NOT_CONNECTED;
    ctx.fail(error, error.number())
}
