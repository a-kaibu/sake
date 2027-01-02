//! 帯のボタン・画像の並び・長方形。

use sake_num::host_len;
use sake_ordered::BTreeMap;
use sake_winapi::args::Hwnd;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::word::Word;

use super::{Adding, Bar, Bars, Next, Procedure, Request, Seen, ask, done, held, lacking, message, refused, settling};
use super::super::{Button, Counted, Label, Read, Slot, button_at, flat, framed, read, read_wide, words};
use crate::cases::Comctl32Case;

/// iString がこれより小さければ文字の番号。
const STRING_INDEX_LIMIT: u32 = 0x1_0000;
/// ボタンの文字の長さの上限。
const LIMIT: usize = 0x7FFF;

/// TB_ADDBUTTONSW: `count` 個の TBBUTTON を並びの終わりに足す。
///
/// # 契約
/// - 拒む: TB_BUTTONSTRUCTSIZE の前
/// - 後: ボタンを読み始める @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn add(state: &mut Bars<'_>, hwnd: Hwnd, count: u32, list: u32) -> Procedure {
    if !held(state.bars, hwnd)?.state.sized {
        return Err(message());
    }
    next(state, Adding { hwnd, count, list, added: Vec::new() })
}

/// 次のボタンを読み、文字があれば測る。全て読んだら足して大きさを決める。
///
/// # 契約
/// - 拒む: 状態の無い帯、番号の文字、長すぎる文字
/// - 失敗: 読めない番地
/// - 後: 文字の寸法の問いか、ボタンを足して大きさを決める @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn next(state: &mut Bars<'_>, mut adding: Adding) -> Procedure {
    loop {
        let index = u32::try_from(adding.added.len()).map_err(|_| message())?;
        if index >= adding.count {
            held(state.bars, adding.hwnd)?.state.buttons.extend(adding.added);
            return settling::settle(adding.hwnd, Counted::Images, 1);
        }
        let at = Va::new(button_at(Slot { list: adding.list, index }, state.word));
        let Read { button, string } = match state.word {
            Word::Narrow => read(&state.guest.words::<5>(at)?),
            Word::Wide => read_wide(&state.guest.words::<8>(at)?),
        };
        match u32::try_from(string).map_err(|_| message())? {
            0 => adding.added.push(Button { label: None, ..button }),
            1..STRING_INDEX_LIMIT => return Err(message()),
            string => {
                let font = held(state.bars, adding.hwnd)?.font;
                let units = state.guest.wide_string(Va::new(string), LIMIT)?.ok_or_else(message)?;
                return ask(Request::Measure { font, units }, Next::Measured(adding, button));
            }
        }
    }
}

/// 文字を測ったボタンを足して、次へ。
///
/// # 契約
/// - 拒む: ANSI にできない文字
/// - 後: 次のボタンへ @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn measured(state: &mut Bars<'_>, mut adding: Adding, button: Button, label: Option<Label>) -> Procedure {
    let label = label.ok_or_else(message)?;
    adding.added.push(Button { label: Some(label), ..button });
    next(state, adding)
}

/// WM_NCCALCSIZE: 仕切り線の分だけ上を縮める。
///
/// # 契約
/// - 拒む: 無いウィンドウ、書けない番地
/// - 失敗: 読めない番地
/// - 後: CCS_NODIVIDER でなければ長方形の上を 2 増やして 0 @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn calculated(guest: &mut Guest<'_>, rect: u32, seen: Option<Seen>) -> Procedure {
    if !super::super::divided(seen.ok_or_else(lacking)?.style) {
        return done(0);
    }
    let [left, top, right, bottom] = guest.words::<4>(Va::new(rect))?;
    let inner = framed(sake_geom::Rect { left, top, right, bottom });
    guest.write_words(Va::new(rect), &[inner.left, inner.top, inner.right, inner.bottom]).map_err(|_| message())?;
    done(0)
}

/// TB_SETIMAGELIST: 画像の並びを替えて、前のものを返す。
///
/// # 契約
/// - 拒む: 無い画像の並び、状態の無い帯
/// - 後: 前の並び (帯の大きさは変えない) @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn images(bars: &mut BTreeMap<u32, Bar>, hwnd: Hwnd, list: u32, size: Option<sake_geom::Size<i32>>) -> Procedure {
    if list != 0 && size.is_none() {
        return Err(refused(Comctl32Case::ToolbarImages));
    }
    let state = &mut held(bars, hwnd)?.state;
    let before = core::mem::replace(&mut state.images, list);
    state.image = size;
    done(before)
}

/// TB_GETITEMRECT: `index` 番目のボタンの長方形を `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 無いウィンドウ、状態の無い帯、範囲の外、書けない番地
/// - 後: 長方形を書いて TRUE @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn item(state: &mut Bars<'_>, hwnd: Hwnd, (index, out): (u32, u32), seen: Option<Seen>) -> Procedure {
    let style = seen.ok_or_else(lacking)?.style;
    let items = held(state.bars, hwnd)?.state.items(flat(style));
    let rect = items.get(host_len(index)).ok_or_else(message)?;
    let words = [rect.left, rect.top, rect.right, rect.bottom].map(i32::cast_unsigned);
    state.guest.write_words(Va::new(out), &words).map_err(|_| message())?;
    done(1)
}

/// TB_GETBUTTON: `index` 番目のボタンの TBBUTTON を `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 状態の無い帯、範囲の外、文字のあるボタン、書けない番地
/// - 後: 呼んだ幅の TBBUTTON を書いて TRUE @test(sake::guests toolbarex::the_default_host_matches_windows)
pub(super) fn button(state: &mut Bars<'_>, hwnd: Hwnd, index: u32, out: u32) -> Procedure {
    let found = held(state.bars, hwnd)?.state.buttons.get(host_len(index)).and_then(|button| words(button, state.word));
    state.guest.write_words(Va::new(out), &found.ok_or_else(message)?).map_err(|_| message())?;
    done(1)
}

/// TB_GETMAXSIZE: 全てのボタンの大きさを `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 状態の無い帯、書けない番地
/// - 後: 幅と高さを書いて TRUE @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn maximum(state: &mut Bars<'_>, hwnd: Hwnd, out: u32) -> Procedure {
    let size = held(state.bars, hwnd)?.state.max_size();
    state.guest.write_words(Va::new(out), &[size.width.cast_unsigned(), size.height.cast_unsigned()]).map_err(|_| message())?;
    done(1)
}
