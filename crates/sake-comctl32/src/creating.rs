//! 帯のウィンドウの作成が見るもの。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;

use crate::{Comctl32, needs};

/// 帯の WM_CREATE・WM_NCCREATE が見る、作成の様式と manifest の版。
#[derive(Clone, Copy)]
pub(crate) struct Creating {
    /// CREATESTRUCT の様式。
    pub(crate) style: u32,
    /// Common-Controls 6 の manifest のあるプロセスか。
    pub(crate) version6: bool,
}

/// CREATESTRUCT `structure` の様式と版。
///
/// # 契約
/// - 拒む: manifest を読めなければ `End`
/// - 後: 様式と版。CREATESTRUCT を読めなければ access violation の答え @test(sake::guests toolbar::the_default_host_matches_windows) @test(sake::guests rebar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — manifest を読むために借りる
pub(crate) fn creating(ctx: &mut Ctx<'_, '_, Comctl32>, structure: u32) -> Result<Result<Creating, Reply>, End> {
    let style = match sake_user32::controls::create_style(&mut ctx.on::<sake_user32::User>(), structure)? {
        Ok(style) => style,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok(Creating { style, version6: needs::is_version6(ctx)? }))
}
