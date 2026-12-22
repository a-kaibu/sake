//! msacm32 が他の DLL に頼むこと。

use super::Msacm32;
use crate::run::CodePage;
use crate::win::ctx::Ctx;
use crate::win::kernel32::codepage::{ansi, wide};
use crate::win::user32::icons;

/// 絵を持つ駆動部の HICON。仮想の駆動部の絵は、user32 の共有のアプリケーションの絵。
///
/// # 契約
/// - 後: 0 でない共有の HICON @test(sake::guests dxsound::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルは user32 の表の値 (渡すだけ)
#[flux_rs::spec(fn() -> u32)]
pub(super) fn driver_icon() -> u32 {
    icons::application_icon()
}

/// 構造体の文字列の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Text {
    /// 既定の ANSI のコードページ。
    Ansi,
    /// UTF-16。
    Wide,
}

/// 駆動部の表の文字列 `bytes` (1252) を、`room` 文字の欄のバイトにする。
///
/// # 契約
/// - 拒む: 既定のコードページに直せなければ `None`
/// - 後: 後ろを 0 で埋めた欄 @test(sake::guests acmadmin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&Ctx<Msacm32>, &[u8], Text, usize) -> Option<Vec<u8>>)]
pub(super) fn text(ctx: &Ctx<'_, '_, Msacm32>, bytes: &[u8], text: Text, room: usize) -> Option<Vec<u8>> {
    let mut units = wide(bytes, CodePage::Western)?;
    match text {
        Text::Ansi => {
            let mut bytes = ansi(&units, ctx.view().core.code_page)?;
            bytes.resize(room, 0);
            Some(bytes)
        }
        Text::Wide => {
            units.resize(room, 0);
            Some(units.into_iter().flat_map(u16::to_le_bytes).collect())
        }
    }
}
