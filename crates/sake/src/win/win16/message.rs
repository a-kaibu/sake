//! 二つの幅のウィンドウの手続きの間で、メッセージの引数と、引数の先の構造体を渡す。
//!
//! 引数の形は [`sake_win16::message`] が決め、ここはその先の構造体と文字列を、呼ばれる側のスタックへ置く写しにする。

use sake_win16::layout::{self, Field};
use sake_win16::message::{Refused, Shape, Thin, Wide, answers_handle, shape};

use super::cases::Win16Case;
use super::gate::{Settle, Arg, UNCHANGED, Returned};
use super::layout::{bytes16, put16, refused, widened_at};
use super::outside;
use crate::end::End;
use crate::guest::Va;
use crate::win::api::unsupported;
use crate::win::env::abi::{self, Guest};
use crate::win::{Env, Windows, state};

/// 16 ビットのスタックに置く写し。
pub(super) struct Copy16 {
    pub(super) bytes: Vec<u8>,
    /// 前に置いた写しの番地を入れる (位置, 写しの番号)。
    pub(super) links: Vec<(usize, usize)>,
}

/// lParam。
#[derive(Clone, Copy, Debug)]
pub(super) enum Last {
    /// 値。
    Value(u32),
    /// 最後に置いた写しの far の番地。
    Copy,
}

/// 16 ビットの形の、ウィンドウの手続きの呼び出し。
pub(super) struct Narrow {
    pub(super) hwnd: u16,
    pub(super) message: u16,
    pub(super) word: u16,
    pub(super) last: Last,
    pub(super) copies: Vec<Copy16>,
    pub(super) answer: Settle,
    pub(super) keep: Vec<u32>,
}

/// `WM_GETTEXT` の写しの上限。16 ビットのスタックに置ける大きさに抑える。
const TEXT_ROOM: u32 = 0x4000;
/// `NCCALCSIZE_PARAMS` の中の、`WINDOWPOS` の番地の位置 (16 ビットの形)。
const SIZES_LINK: usize = 24;
/// `CREATESTRUCT` の中の、表題とクラスの名前の番地の位置 (32 ビットの形、16 ビットの形)。
const CREATE_LINKS: [(usize, usize); 2] = [(36, 22), (40, 26)];

/// 引数の形を変えられない訳を、止まる理由にする。
///
/// # 契約
/// - 後: 表に無いメッセージは扱わない使い方、番号が尽きたなら資源の限り @test(sake::win16 what_is_not_listed_is_named)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(Refused) -> End)]
pub(super) fn unshaped(refusal: Refused) -> End {
    match refusal {
        Refused::Unlisted => unsupported("WindowProc", Win16Case::MessageShape),
        Refused::Numbers => End::Limit(kome::Resource::HostMemory),
    }
}

/// 番地 `at` の、0 で終わる文字列 (0 も含む)。
///
/// # 契約
/// - 拒む: 読めないか 64 KiB までに終わらなければ `End`
/// - 後: 終わりの 0 も含めたバイト @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, u32) -> Result<Vec<u8>, End>)]
fn string_at(win: &Windows, env: &mut Env<'_>, at: u32) -> Result<Vec<u8>, End> {
    let found = abi::read_c_string(win.core.process, env, Va::new(at), 0x1_0000).or_fault()?.map_err(|_| outside())?;
    let mut bytes = found.ok_or_else(outside)?;
    bytes.push(0);
    Ok(bytes)
}

/// `bytes` の位置 `at` の 32 ビットの値。
///
/// # 契約
/// - 拒む: `bytes` の外なら `End`
/// - 後: 位置 `at` からの 4 バイトの値 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&[u8], usize) -> Result<u32, End>)]
fn long_at(bytes: &[u8], at: usize) -> Result<u32, End> {
    bytes.get(at..).and_then(<[u8]>::first_chunk::<4>).copied().map(u32::from_le_bytes).ok_or(state("メッセージの構造体の長さ"))
}

/// 32 ビットの側の構造体 `at` の、16 ビットの形。
///
/// # 契約
/// - 拒む: 読めないか変えられなければ `End`
/// - 後: 構造体の 16 ビットの形 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 番号を付けた後か、読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, u32, &[Field]) -> Result<Vec<u8>, End>)]
fn structure(win: &mut Windows, env: &mut Env<'_>, at: u32, fields: &[Field]) -> Result<Vec<u8>, End> {
    let wide = bytes16(win, env, Va::new(at), layout::wide_len(fields))?;
    layout::narrow(win, fields, &wide).map_err(refused)
}

/// 32 ビットの `CREATESTRUCT` を、文字列の写しと一緒に 16 ビットの形にする。
///
/// # 契約
/// - 拒む: 読めないか変えられなければ `End`
/// - 後: 表題とクラスの名前の写しの後に、それを指す CREATESTRUCT @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 番号を付けた後か、読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, u32) -> Result<Vec<Copy16>, End>)]
fn creation(win: &mut Windows, env: &mut Env<'_>, at: u32) -> Result<Vec<Copy16>, End> {
    let wide = bytes16(win, env, Va::new(at), layout::wide_len(layout::CREATE))?;
    let mut bytes = layout::narrow(win, layout::CREATE, &wide).map_err(refused)?;
    let (mut copies, mut links) = (Vec::new(), Vec::new());
    for (from, to) in CREATE_LINKS {
        let name = long_at(&wide, from)?;
        if name >> 16 == 0 {
            // クラスの番号 (アトム) と、無い表題。
            bytes.get_mut(to..).and_then(<[u8]>::first_chunk_mut::<4>).ok_or(state("CREATESTRUCT"))?.copy_from_slice(&name.to_le_bytes());
        } else {
            links.push((to, copies.len()));
            copies.push(Copy16 { bytes: string_at(win, env, name)?, links: Vec::new() });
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
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 番号を付けた後か、読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, [u32; 4]) -> Result<Narrow, End>)]
pub(super) fn narrow_call(win: &mut Windows, env: &mut Env<'_>, [hwnd, message, word, long_param]: [u32; 4]) -> Result<Narrow, End> {
    let from = Wide { message, word, long: long_param };
    let kind = shape(message, word).ok_or_else(|| unshaped(Refused::Unlisted))?;
    let hwnd = win.narrow_handle(hwnd)?;
    let thin = sake_win16::message::narrow(win, from).map_err(unshaped)?;
    let answer = if answers_handle(message) { Settle(|win, _, returned| Ok(win.wide_handle(returned.value))) } else { UNCHANGED };
    let one = |bytes| vec![Copy16 { bytes, links: Vec::new() }];
    let (copies, answer, keep) = match kind {
        _ if long_param == 0 => (Vec::new(), answer, Vec::new()),
        Shape::Plain | Shape::Signed | Shape::WordHandle | Shape::LongHandle | Shape::HandleLow | Shape::HandleHigh | Shape::Color(_) => (Vec::new(), answer, Vec::new()),
        Shape::Struct(fields) => (one(structure(win, env, long_param, fields)?), Settle(written_back), vec![message, word, long_param]),
        Shape::Sizes => {
            let position = bytes16(win, env, Va::new(long_param.wrapping_add(48)), 4)?;
            let position = structure(win, env, long_at(&position, 0)?, layout::POSITION)?;
            let mut bytes = structure(win, env, long_param, layout::RECTS)?;
            bytes.extend_from_slice(&[0; 4]);
            let copies = vec![Copy16 { bytes: position, links: Vec::new() }, Copy16 { bytes, links: vec![(SIZES_LINK, 0)] }];
            (copies, Settle(written_back), vec![message, word, long_param])
        }
        Shape::Create => (creation(win, env, long_param)?, UNCHANGED, Vec::new()),
        Shape::Text => (one(string_at(win, env, long_param)?), UNCHANGED, Vec::new()),
        Shape::Fill => {
            let room = word.min(TEXT_ROOM);
            let bytes = vec![0; usize::try_from(room.max(1)).map_err(|_| state("WM_GETTEXT"))?];
            (one(bytes), Settle(filled_back), vec![long_param, room])
        }
    };
    let last = if copies.is_empty() { Last::Value(thin.long) } else { Last::Copy };
    // 写しを縮めたら、書いてよいバイト数もその大きさにする。
    let word = if kind == Shape::Fill { u16::try_from(word.min(TEXT_ROOM)).map_err(|_| state("WM_GETTEXT"))? } else { thin.word };
    Ok(Narrow { hwnd, message: thin.message, word, last, copies, answer, keep })
}

/// 16 ビットの手続きが写しに書いた文字列を、32 ビットの側へ写す。
///
/// # 契約
/// - 拒む: 読み書きできなければ `End`
/// - 後: 手続きが書いた文字列を、終わりの 0 まで写す @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: env
/// - 失敗: 変えうる env — 写す途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Returned) -> Result<u32, End>)]
fn filled_back(win: &mut Windows, env: &mut Env<'_>, returned: &Returned) -> Result<u32, End> {
    let (&[to, room], Some(at)) = (&returned.keep[..], returned.scratch.last()) else { return Err(state("WM_GETTEXT")) };
    let len = usize::try_from((returned.value & 0xFFFF).saturating_add(1).min(room)).map_err(|_| state("WM_GETTEXT"))?;
    let bytes = bytes16(win, env, *at, len)?;
    put16(win, env, Va::new(to), &bytes)?;
    Ok(returned.value)
}

/// 16 ビットの手続きが写しで変えた欄を、32 ビットの側の構造体へ写す。
///
/// # 契約
/// - 拒む: 読み書きできないか変えられなければ `End`
/// - 後: 手続きが変えた欄だけを写す @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: win, env
/// - 失敗: 変えうる win, env — 番号を付けた後か、写す途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&mut Windows, &mut Env, &Returned) -> Result<u32, End>)]
fn written_back(win: &mut Windows, env: &mut Env<'_>, returned: &Returned) -> Result<u32, End> {
    let [message, word, to] = returned.keep[..] else { return Err(state("メッセージの書き戻し")) };
    let (Some(fields), Some(at)) = (written(message, word), returned.scratch.last()) else { return Err(state("メッセージの書き戻し")) };
    let after = bytes16(win, env, *at, layout::thin_len(fields))?;
    let wide = bytes16(win, env, Va::new(to), layout::wide_len(fields))?;
    let before = layout::narrow(win, fields, &wide).map_err(refused)?;
    let merged = layout::merge(win, fields, &wide, &before, &after).map_err(refused)?;
    put16(win, env, Va::new(to), &merged)?;
    Ok(returned.value)
}

/// メッセージの受け手が書き戻す構造体の欄。
///
/// # 契約
/// - 拒む: 書き戻す構造体の無いメッセージなら `None`
/// - 後: 書き戻す構造体の欄 @test(sake::win16gui a_window_procedure_sees_narrow_messages)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<&[Field]>)]
pub(super) fn written(message: u32, word: u32) -> Option<&'static [Field]> {
    match shape(message, word)? {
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
        | Shape::Fill => None,
    }
}

/// 32 ビットの形にした引数と、lParam の先の写し。
pub(super) struct Widened {
    pub(super) args: [Arg; 3],
    /// 受け手が書き戻す構造体の欄。
    pub(super) back: Option<&'static [Field]>,
}

/// 16 ビットの形の引数を、32 ビットのウィンドウの手続きの引数にする。
///
/// # 契約
/// - 拒む: 表に無いメッセージ、指す所の無い far ポインターなら `End`
/// - 後: 32 ビットの引数と、lParam の先の写し @test(sake::win16gui a_window_procedure_sees_narrow_messages)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(&Windows, &mut Env, Thin) -> Result<Widened, End>)]
pub(super) fn widen_call(win: &Windows, env: &mut Env<'_>, from: Thin) -> Result<Widened, End> {
    let wide = sake_win16::message::widen(win, from).map_err(unshaped)?;
    let kind = shape(wide.message, wide.word).ok_or_else(|| unshaped(Refused::Unlisted))?;
    let last = match kind {
        Shape::Plain | Shape::Signed | Shape::WordHandle | Shape::LongHandle | Shape::HandleLow | Shape::HandleHigh | Shape::Color(_) => Arg::Value(wide.long),
        _ if from.long == 0 => Arg::Value(0),
        Shape::Struct(fields) => Arg::Bytes(widened_at(win, env, from.long, fields)?),
        Shape::Sizes => {
            // WINDOWPOS は、三つの長方形の後ろに置いた写しの番地を 32 ビットの側が読む。写しの番地はスタックに置くときに決まる。
            let link = bytes16(win, env, Va::new(win.far(from.long)?.wrapping_add(24)), 4)?;
            let position = widened_at(win, env, long_at(&link, 0)?, layout::POSITION)?;
            Arg::Linked { bytes: widened_at(win, env, from.long, layout::RECTS)?, then: position }
        }
        Shape::Create => Arg::Bytes(widened_at(win, env, from.long, layout::CREATE)?),
        Shape::Text | Shape::Fill => Arg::Value(win.far(from.long)?),
    };
    let back = if from.long == 0 { None } else { written(wide.message, wide.word) };
    Ok(Widened { args: [Arg::Value(wide.message), Arg::Value(wide.word), last], back })
}
