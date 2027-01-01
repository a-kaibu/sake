//! TCM_INSERTITEMA と TCM_INSERTITEMW。

use super::{API, ITEM_WORDS, Item, NONE, TCIF_IMAGE, TCIF_TEXT, count, state_of};
use super::selection::changed;
use super::super::{Holder, text_at};
use crate::cases::User32Case;
use crate::Encoding;
use crate::User;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage;

/// TCM_INSERTITEMA と TCM_INSERTITEMW: 見出しを `index` 番目の前に足す。見えるタブは描き直しを求める。
///
/// # 契約
/// - 拒む: 文字と像の他の欄か、並びの終わりより後の位置と、[`item_text`] の拒む文字なら `End`
/// - 後: 渡した文字と像 (利用者の値は 0) の見出しを足してその位置を返す。最初の見出しは選んだ見出しになり、選んだ見出しより前に足せば選びは後ろへずれる。TCITEMA か文字を読めなければ access violation の答え @test(sake::guests qlieconf::the_default_host_matches_windows) @test(sake::guests sheetwide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32, (u32, Encoding)) -> Result<Reply, End>)]
pub(super) fn insert(ctx: &mut Ctx<'_, '_, User>, holder: Holder, index: u32, (lparam, encoding): (u32, Encoding)) -> Result<Reply, End> {
    let [mask, _, _, text, _, image, _] = match ctx.read_or_raise::<[u32; ITEM_WORDS]>(Va::new(lparam))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask & !TCIF_IMAGE != TCIF_TEXT || index > count(state_of(ctx.dll_mut(), holder)?)? {
        return Err(unsupported(API, User32Case::TabItemForm));
    }
    let text = match item_text(ctx, encoding, text)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    // TCIF_IMAGE の無い見出しの像は無い (-1)。
    let image = if mask & TCIF_IMAGE != 0 { image } else { NONE };
    state_of(ctx.dll_mut(), holder)?.insert(sake::guest::host_len(index), Item { text, image, param: 0 }).ok_or(unsupported(API, User32Case::TabItemForm))?;
    changed(ctx, holder, index)
}

/// TCITEM の文字 `addr` の、持っておく既定の ANSI コードページのバイト。
///
/// # 契約
/// - 拒む: [`text_at`] の拒むものと、W の文字で長すぎるか既定の ANSI コードページにできないものなら `End`
/// - 後: A は読んだバイト、W は変えたバイト。読めなければ access violation の答え @test(sake::guests sheetwide::the_default_host_matches_windows)
fn item_text(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding, addr: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    const LIMIT: usize = 0x7FFF;
    match encoding {
        Encoding::Ansi => text_at(ctx, API, addr),
        Encoding::Wide if addr == 0 => Err(unsupported(API, User32Case::UnmeasuredNull)),
        Encoding::Wide => {
            let at = ctx.at();
            match abi::read_wide(ctx.core().process, ctx.env(), Va::new(addr), LIMIT).or_raise(at)? {
                Ok(Some(units)) => codepage::ansi(units.units(), ctx.core().code_page).map(Ok).ok_or(unsupported(API, User32Case::TitleNotAnsi)),
                Ok(None) => Err(unsupported(API, User32Case::ControlTextTooLong)),
                Err(reply) => Ok(Err(reply)),
            }
        }
    }
}
