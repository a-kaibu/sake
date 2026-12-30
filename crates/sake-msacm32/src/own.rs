//! アプリが足した駆動部 (acmDriverAddA/W の ACM_DRIVERADDF_FUNCTION)。
//!
//! 駆動部は呼び手の手続き (DRIVERPROC) で、管理は全ての仕事を知らせとして頼む。決まりは Windows 実機 (guest/acmuser.golden) で測った。
//! 並びは、このプロセスだけの駆動部 (新しい順)、Windows に入っている駆動部、全てのプロセスの駆動部の順。全てのプロセスの駆動部が
//! 二つあれば、並びを確かめる関数のたびに入れ替わり、全ての駆動部へ知らせが届く。
//! 手順は [`manage`] と [`flow`]、手順を進めるのは [`run`]。

mod converting;
pub(super) use self::converting::{Asked, suggest, short, begin};
mod describing;
use self::describing::{shape};
pub mod run;

use super::Msacm32;
pub(super) use sake_msacm32_core::state::{Candidate, OpenOwn, OwnFlow};
pub(super) use sake_msacm32_core::state::handles::{Pair, Pick, Want};
use sake_msacm32_core::script::Whom;
use sake_msacm32_core::visit::MOST_GLOBALS;
use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::leaf::Departure;

use sake_msacm32_core::drivers::{Beginning, SUPPORT_CONVERTER, Suggestion};
use self::run::{Operation, depart, start};
pub(crate) use self::run::start as drive;


/// 元の種類を PCM に決めて勧めを聞く旗 (ACM_FORMATSUGGESTF_WFORMATTAG)。
const SUGGEST_TAG: u32 = 0x0001_0000;

/// 終わるプロセスの、残った駆動部を片付ける。片付けた後は `departure` を続ける。
///
/// # 契約
/// - 拒む: [`start`] の拒むもの
/// - 後: 並びの順に DRV_CLOSE・DRV_DISABLE・DRV_FREE を送り (全てのプロセスの駆動部は、二つあればどちらにも送らない)、駆動部の無いプロセスとして終わりを続ける @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Departure) -> Result<Reply, End>)]
pub(crate) fn leave(ctx: &mut Ctx<'_, '_, Msacm32>, departure: Departure) -> Result<Reply, End> {
    let state = &ctx.dll().handles;
    let globals = if state.globals.len() < MOST_GLOBALS { state.roster(true) } else { Vec::new() };
    let everyone = state.roster(false).into_iter().chain(globals).map(|(_, added)| added.whom).collect();
    depart(ctx, everyone, departure)
}
