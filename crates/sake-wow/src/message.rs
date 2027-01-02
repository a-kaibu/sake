//! 二つの幅のウィンドウの手続きの間で、メッセージの引数と、引数の先の構造体を渡す。
//!
//! 引数の形は [`sake_win16::message`] が決め、ここはその先の構造体と文字列を、呼ばれる側のスタックへ置く写しにする。

use kome::Resource;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::unsupported;
use sake::win::cases::Win16Case;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::win16::Win16;
use sake_win16::layout::{self, Field};
use sake_win16::message::{Head, Refused, Shape, Thin, Wide, answers_handle, shape};
use sake_win16::far::low_word;
use sake_win16_core::records;
use sake_win16_core::stack::{Arg, Copy16, Last, Link, Message16};
use sake_win16_core::system::Settle;

use crate::gate::Returned;
use crate::guest::{self, refused};

/// 16 ビットの形の、ウィンドウの手続きの呼び出し。
pub(crate) struct Narrow {
    /// 手続きの引数。
    pub(crate) message: Message16,
    /// 引数の先の写し。
    pub(crate) copies: Vec<Copy16>,
    /// 値の返し方。
    pub(crate) answer: Settle,
    /// 返すときに要る、32 ビットの引数。
    pub(crate) keep: Vec<u32>,
}

/// `WM_GETTEXT` の写しの上限。16 ビットのスタックに置ける大きさに抑える。
const TEXT_ROOM: u32 = 0x4000;
/// `NCCALCSIZE_PARAMS` の中の、`WINDOWPOS` の番地の位置 (16 ビットの形)。
const SIZES_LINK: Link = Link { at: 24, to: 0 };
/// `CREATESTRUCT` の中の、表題とクラスの名前の番地の位置 (32 ビットの形、16 ビットの形)。
const CREATE_LINKS: [(usize, usize); 2] = [(36, 22), (40, 26)];

/// 引数の形を変えられない訳を、止まる理由にする。
///
/// # 契約
/// - 後: 表に無いメッセージは扱わない使い方、番号が尽きたなら資源の限り @test(sake::win16 what_is_not_listed_is_named)
pub(crate) fn unshaped(refusal: Refused) -> End {
    match refusal {
        Refused::Unlisted | Refused::Submenu => unsupported("WindowProc", Win16Case::MessageShape),
        Refused::Numbers => End::Limit(Resource::HostMemory),
    }
}

/// 番地 `at` の、0 で終わる文字列 (0 も含む)。
///
/// # 契約
/// - 拒む: 読めないか 64 KiB までに終わらなければ `End`
/// - 後: 終わりの 0 も含めたバイト @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<Vec<u8>, End>)]
fn string_at(ctx: &mut Ctx<'_, '_, Win16>, at: u32) -> Result<Vec<u8>, End> {
    let mut bytes = guest::string(ctx, Va::new(at))?;
    bytes.push(0);
    Ok(bytes)
}

/// `bytes` の位置 `at` の 32 ビットの値。
///
/// # 契約
/// - 拒む: `bytes` の外なら `End`
/// - 後: 位置 `at` からの 4 バイトの値 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
fn long_at(bytes: &[u8], at: usize) -> Result<u32, End> {
    bytes.get(at..).and_then(<[u8]>::first_chunk::<4>).copied().map(u32::from_le_bytes).ok_or(state("メッセージの構造体の長さ"))
}

/// 32 ビットの側の構造体 `at` の、16 ビットの形。
///
/// # 契約
/// - 拒む: 読めないか変えられなければ `End`
/// - 後: 構造体の 16 ビットの形 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32, &[Field]) -> Result<Vec<u8>, End>)]
fn structure(ctx: &mut Ctx<'_, '_, Win16>, at: u32, fields: &[Field]) -> Result<Vec<u8>, End> {
    let wide = guest::bytes(ctx, Va::new(at), layout::wide_len(fields))?;
    layout::narrow(&mut guest::seen(ctx)?, fields, &wide).map_err(refused)
}

/// 32 ビットの `CREATESTRUCT` を、文字列の写しと一緒に 16 ビットの形にする。
///
/// # 契約
/// - 拒む: 読めないか変えられなければ `End`
/// - 後: 表題とクラスの名前の写しの後に、それを指す CREATESTRUCT @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, u32) -> Result<Vec<Copy16>, End>)]
fn creation(ctx: &mut Ctx<'_, '_, Win16>, at: u32) -> Result<Vec<Copy16>, End> {
    let wide = guest::bytes(ctx, Va::new(at), layout::wide_len(layout::CREATE))?;
    let mut bytes = layout::narrow(&mut guest::seen(ctx)?, layout::CREATE, &wide).map_err(refused)?;
    let (mut copies, mut links) = (Vec::new(), Vec::new());
    for (from, to) in CREATE_LINKS {
        let name = long_at(&wide, from)?;
        if low_word(name) == name {
            // クラスの番号 (アトム) と、無い表題。
            bytes.get_mut(to..).and_then(<[u8]>::first_chunk_mut::<4>).ok_or(state("CREATESTRUCT"))?.copy_from_slice(&name.to_le_bytes());
        } else {
            links.push(Link { at: to, to: copies.len() });
            copies.push(Copy16 { bytes: string_at(ctx, name)?, links: Vec::new() });
        }
    }
    copies.push(Copy16 { bytes, links });
    Ok(copies)
}

/// 32 ビットのウィンドウの手続きの引数を、16 ビットの形にする。
///
/// # 契約
/// - 拒む: 表に無いメッセージ、読めない構造体なら `End`
/// - 後: 16 ビットの引数と、lParam の先の写しと、書き戻し方 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, [u32; 4]) -> Result<Narrow, End>)]
pub(crate) fn narrow_call(ctx: &mut Ctx<'_, '_, Win16>, [hwnd, message, word, long_param]: [u32; 4]) -> Result<Narrow, End> {
    let from = Wide { message, word, long: long_param };
    let kind = shape(from.head()).ok_or_else(|| unshaped(Refused::Unlisted))?;
    let hwnd = guest::narrow(ctx, hwnd)?;
    let thin = sake_win16::message::narrow(&mut guest::seen(ctx)?, from).map_err(unshaped)?;
    let answer = if answers_handle(message) { Settle::Handle } else { Settle::Unchanged };
    let one = |bytes| vec![Copy16 { bytes, links: Vec::new() }];
    let (copies, answer, keep) = match kind {
        _ if long_param == 0 => (Vec::new(), answer, Vec::new()),
        Shape::Plain | Shape::Signed | Shape::WordHandle | Shape::LongHandle | Shape::HandleLow | Shape::HandleHigh | Shape::MenuSelect | Shape::Color(_) | Shape::Button => (Vec::new(), answer, Vec::new()),
        Shape::Struct(fields) => (one(structure(ctx, long_param, fields)?), Settle::Written, vec![message, word, long_param]),
        Shape::Sizes => {
            let position = u32::from_le_bytes(guest::array(ctx, Va::new(long_param).wrapping_add(48))?);
            let position = structure(ctx, position, layout::POSITION)?;
            let mut bytes = structure(ctx, long_param, layout::RECTS)?;
            bytes.extend_from_slice(&[0; 4]);
            let copies = vec![Copy16 { bytes: position, links: Vec::new() }, Copy16 { bytes, links: vec![SIZES_LINK] }];
            (copies, Settle::Written, vec![message, word, long_param])
        }
        Shape::Create => (creation(ctx, long_param)?, Settle::Unchanged, Vec::new()),
        Shape::Text => (one(string_at(ctx, long_param)?), Settle::Unchanged, Vec::new()),
        Shape::Fill => {
            let room = word.min(TEXT_ROOM);
            let bytes = vec![0; usize::try_from(room.max(1)).map_err(|_| state("WM_GETTEXT"))?];
            (one(bytes), Settle::Filled, vec![long_param, room])
        }
    };
    let last = if copies.is_empty() { Last::Value(thin.long) } else { Last::Copy };
    // 写しを縮めたら、書いてよいバイト数もその大きさにする。
    let word = if kind == Shape::Fill { u16::try_from(word.min(TEXT_ROOM)).map_err(|_| state("WM_GETTEXT"))? } else { thin.word };
    Ok(Narrow { message: Message16 { hwnd, message: thin.message, word, last }, copies, answer, keep })
}

/// 16 ビットの手続きが写しに書いた文字列を、32 ビットの側へ写す。
///
/// # 契約
/// - 拒む: 読み書きできなければ `End`
/// - 後: 手続きが書いた文字列を、終わりの 0 まで写す @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Returned) -> Result<u32, End>)]
pub(crate) fn filled_back(ctx: &mut Ctx<'_, '_, Win16>, returned: &Returned) -> Result<u32, End> {
    let (&[to, room], Some(at)) = (&returned.keep[..], returned.scratch.last()) else { return Err(state("WM_GETTEXT")) };
    let len = usize::try_from(records::Filled { value: returned.value, room }.copied()).map_err(|_| state("WM_GETTEXT"))?;
    let bytes = guest::bytes(ctx, *at, len)?;
    guest::put(ctx, Va::new(to), &bytes)?;
    Ok(returned.value)
}

/// 16 ビットの手続きが写しで変えた欄を、32 ビットの側の構造体へ写す。
///
/// # 契約
/// - 拒む: 読み書きできないか変えられなければ `End`
/// - 後: 手続きが変えた欄だけを写す @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, &Returned) -> Result<u32, End>)]
pub(crate) fn written_back(ctx: &mut Ctx<'_, '_, Win16>, returned: &Returned) -> Result<u32, End> {
    let [message, word, to] = returned.keep[..] else { return Err(state("メッセージの書き戻し")) };
    let (Some(fields), Some(at)) = (written(message, word), returned.scratch.last()) else { return Err(state("メッセージの書き戻し")) };
    let after = guest::bytes(ctx, *at, layout::thin_len(fields))?;
    let wide = guest::bytes(ctx, Va::new(to), layout::wide_len(fields))?;
    let before = layout::narrow(&mut guest::seen(ctx)?, fields, &wide).map_err(refused)?;
    let merged = layout::merge(&guest::seen(ctx)?, fields, &wide, &before, &after).map_err(refused)?;
    guest::put(ctx, Va::new(to), &merged)?;
    Ok(returned.value)
}

/// メッセージの受け手が書き戻す構造体の欄。
///
/// # 契約
/// - 拒む: 書き戻す構造体の無いメッセージなら `None`
/// - 後: 書き戻す構造体の欄 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
pub(crate) fn written(message: u32, word: u32) -> Option<&'static [Field]> {
    match shape(Head { message, word })? {
        Shape::Struct(fields) => Some(fields),
        Shape::Sizes => Some(layout::RECTS),
        Shape::Plain
        | Shape::Signed
        | Shape::WordHandle
        | Shape::LongHandle
        | Shape::HandleLow
        | Shape::HandleHigh
        | Shape::Color(_)
        | Shape::Create
        | Shape::Text
        | Shape::Fill
        | Shape::MenuSelect | Shape::Button => None,
    }
}

/// 32 ビットの形にした引数と、lParam の先の写し。
pub(crate) struct Widened {
    pub(crate) args: [Arg; 3],
    /// 受け手が書き戻す構造体の欄。
    pub(crate) back: Option<&'static [Field]>,
    /// 答えがハンドルか。
    pub(crate) answers_handle: bool,
}

/// 16 ビットの形の引数を、32 ビットのウィンドウの手続きの引数にする。
///
/// # 契約
/// - 拒む: 表に無いメッセージ、指す所の無い far ポインターなら `End`
/// - 後: 32 ビットの引数と、lParam の先の写し @test(sake::win16gui a_window_procedure_sees_narrow_messages)
#[flux_rs::spec(fn(&mut Ctx<Win16>, Thin) -> Result<Widened, End>)]
pub(crate) fn widen_call(ctx: &mut Ctx<'_, '_, Win16>, from: Thin) -> Result<Widened, End> {
    let wide = sake_win16::message::widen(&guest::seen(ctx)?, from).map_err(unshaped)?;
    let kind = shape(wide.head()).ok_or_else(|| unshaped(Refused::Unlisted))?;
    let last = match kind {
        Shape::Plain | Shape::Signed | Shape::WordHandle | Shape::LongHandle | Shape::HandleLow | Shape::HandleHigh | Shape::MenuSelect | Shape::Color(_) | Shape::Button => Arg::Value(wide.long),
        _ if from.long == 0 => Arg::Value(0),
        Shape::Struct(fields) => Arg::Bytes(guest::widened_at(ctx, from.long, fields)?),
        Shape::Sizes => {
            // WINDOWPOS は、三つの長方形の後ろに置いた写しの番地を 32 ビットの側が読む。写しの番地はスタックに置くときに決まる。
            let link = Va::new(guest::far(ctx, from.long)?).wrapping_add(24);
            let position = u32::from_le_bytes(guest::array(ctx, link)?);
            let position = guest::widened_at(ctx, position, layout::POSITION)?;
            Arg::Linked { bytes: guest::widened_at(ctx, from.long, layout::RECTS)?, then: position }
        }
        Shape::Create => Arg::Bytes(guest::widened_at(ctx, from.long, layout::CREATE)?),
        Shape::Text | Shape::Fill => Arg::Value(guest::far(ctx, from.long)?),
    };
    let back = if from.long == 0 { None } else { written(wide.message, wide.word) };
    Ok(Widened { args: [Arg::Value(wide.message), Arg::Value(wide.word), last], back, answers_handle: answers_handle(wide.message) })
}
