//! 項目の文字を呼び出し側に渡す段 ([`super`])。持たない文字は親に LVN_GETDISPINFO で問う。
//!
//! Windows 実機 (guest/listwide.golden) で測った決まり:
//! - W の呼び出しは、呼び出し側の入れ物を親に渡す。A の呼び出しは、一覧の持つ別の入れ物を渡す。
//! - W の親を持つ W の呼び出しは、LVM_GETITEMTEXTW なら親の指した文字を入れ物に入る分と NUL を写して指した文字全体の長さを答え、
//!   LVM_GETITEMW なら親の指した番地を pszText に書いて写さない。
//! - 他の組 (A の呼び出しか A の親) は、親の指した文字を呼び出し側の形に替えて入れ物に写す。入り切らなければ入れ物の大きさだけ写して
//!   NUL を書かず、写した数を答える。

use sake_user32_core::listview::rows::wide_bytes;
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{TRUE, unsupported};
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage;
use sake_user32_core::listview::rows::converted;

use sake_user32_core::listview::notice::{Ask, answered, image_answered};
use sake_user32_core::listview::act::{Act, Wanted};
use super::{API, WM_NOTIFY, state_of, text, then};
use crate::cases::User32Case;
use crate::seq::{self, Check, Param, Send, Step};
use crate::{Encoding, User};

/// 項目の文字 `ask` を `encoding` の呼び出し側に渡す。
///
/// # 契約
/// - 拒む: 項目が無いか、入れ物の大きさが 0 か、ゲストのメモリが足りなければ `End`
/// - 後: 持つ文字は写し、持たない文字は親に問う段を始める @test(sake::guests listwide::the_default_host_matches_windows) @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入れ物を取った後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Ask, (Wanted, Encoding)) -> Result<Reply, End>)]
pub(super) fn fetch(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, ask: Ask, (wanted, encoding): (Wanted, Encoding)) -> Result<Reply, End> {
    let Ask { item, subitem, buffer, room, image, .. } = ask;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let parent = Hwnd(list.parent);
    let id = list.id;
    // 列の無い副項目も親に問う。
    let row = list.row(item).ok_or(unsupported(API, User32Case::ListItemForm))?;
    if room == 0 {
        return Err(unsupported(API, User32Case::ListItemForm));
    }
    if let Some(held) = row.cell(subitem).cloned() {
        let length = text::write(ctx, &held, buffer, room, encoding)?;
        if image != 0 {
            return ask_image(ctx, hwnd, Ask { text: false, ..ask });
        }
        return Ok(Reply::Return(match wanted {
            Wanted::Text => length,
            Wanted::Item(_) => TRUE,
        }));
    }
    let lent = match encoding {
        Encoding::Wide => 0,
        Encoding::Ansi => {
            let size = wide_bytes(room).ok_or(unsupported(API, User32Case::ListItemForm))?;
            ctx.heap_alloc_zeroed(size)?.ok_or(unsupported(API, User32Case::ListItemForm))?
        }
    };
    let asked = if lent == 0 { buffer } else { lent };
    if lent == 0 {
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &[0, 0]).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    }
    let send = Step::Send(Send { hwnd: parent, message: WM_NOTIFY, wparam: Param::Value(id), lparam: Param::ListAsk { list: hwnd, ask: Ask { buffer: asked, ..ask } }, check: Check::ListText(image, true) });
    seq::answering(ctx, vec![send, then(hwnd, Act::Copy { buffer, room, wanted, wide: encoding == Encoding::Wide, lent })], 0)
}

/// 像の番号だけを親に問い、答えを呼び出し側の欄に書いて TRUE を返す。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Ask) -> Result<Reply, End>)]
pub(super) fn ask_image(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, ask: Ask) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let (parent, id) = (Hwnd(list.parent), list.id);
    let send = Step::Send(Send { hwnd: parent, message: WM_NOTIFY, wparam: Param::Value(id), lparam: Param::ListAsk { list: hwnd, ask }, check: Check::ListText(ask.image, false) });
    seq::answering(ctx, vec![send, Step::Finish(TRUE)], TRUE)
}

/// 親の戻した NMLVDISPINFO `block` を受ける。像の番号は呼び出し側の欄 `image` に書き、文字を問うたなら pszText を返す。
///
/// # 契約
/// - 拒む: 中身が短いか、親が文字を指さないか、欄に書けなければ `End`
/// - 後: 上の通り @test(sake::guests listicon::the_default_host_matches_windows)
pub(crate) fn received(ctx: &mut Ctx<'_, '_, User>, block: Option<&[u8]>, (image, text): (u32, bool)) -> Result<u32, End> {
    let block = block.ok_or(sake::win::state("知らせの中身が無い"))?;
    if image != 0 {
        let number = image_answered(block).ok_or(sake::win::state("知らせの中身が短い"))?;
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(image), &le_bytes(&[number])).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    }
    if !text {
        return Ok(0);
    }
    answered(block).ok_or(unsupported(API, User32Case::NonDefaultAnswer))
}

/// 親の指した文字 `given` を呼び出し側に渡し、呼び出しの答えを返す。貸した入れ物 `lent` は返す。
///
/// # 契約
/// - 拒む: 文字を読めないか書けないか、A で既定の ANSI コードページにできない文字なら `End`
/// - 後: 頭の決まりのとおりに写すか番地を書く @test(sake::guests listwide::the_default_host_matches_windows)
pub(super) fn deliver(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, given: u32, (buffer, room, wanted, wide, lent): (u32, u32, Wanted, bool, u32)) -> Result<u32, End> {
    // 親の指した文字は、知らせの形式の文字。
    let source = if state_of(ctx.dll_mut(), hwnd)?.unicode { Encoding::Wide } else { Encoding::Ansi };
    let direct = wide && source == Encoding::Wide;
    if direct && let Wanted::Item(field) = wanted {
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(field), &le_bytes(&[given])).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
        return Ok(TRUE);
    }
    let Ok(units) = text::read(ctx, given, source)? else {
        return Err(unsupported(API, User32Case::UnreadableWritableMemory));
    };
    let length = if direct {
        text::write(ctx, &units, buffer, room, Encoding::Wide)?;
        units.len()
    } else if wide {
        let bytes: Vec<u8> = head(&units, room)?.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
        units.len().min(sake::guest::host_len(room))
    } else {
        let ansi = codepage::ansi(&units, ctx.core().code_page).ok_or(unsupported(API, User32Case::TitleNotAnsi))?;
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buffer), &head(&ansi, room)?).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
        ansi.len().min(sake::guest::host_len(room))
    };
    if lent != 0 && !ctx.heap_free(lent) {
        return Err(sake::win::state("貸した入れ物を返せない"));
    }
    match wanted {
        Wanted::Text => u32::try_from(length).map_err(|_| sake::win::state("文字の長さが 32 ビットを超えた")),
        Wanted::Item(_) => Ok(TRUE),
    }
}

/// `text` の頭の、`room` 単位の入れ物に書く分。
fn head<T: Copy + Default>(text: &[T], room: u32) -> Result<Vec<T>, End> {
    converted(text, sake::guest::host_len(room)).ok_or(unsupported(API, User32Case::ListItemForm))
}
