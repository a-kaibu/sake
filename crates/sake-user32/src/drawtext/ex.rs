//! DrawTextExA・W。引数の DRAWTEXTPARAMS が NULL なら DrawText と同じ。あれば、大きさを測る旗で余白とタブの長さを足して
//! 測る。計算と Windows 実機の規則は [`sake_user32_core::drawtextex`]。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, read_rect_16, unsupported};
use sake::win::args::{DataLength, Flags, Hdc};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::codepage;
use sake::run::CodePage;
use sake_geom::{Point, Size};
use sake_user32_core::drawtextex::{self, DRAWN_AT, SIZE};
use sake_user32_core::extents::{box_at, width_between};

use super::{Measured, caption, draw_text_w, measure, measure_wrapped, read_text};
use crate::cases::User32Case;
use crate::needs::{self, text_cell};
use crate::User;

/// 関数の表。
pub static APIS: [Api; 2] = [
    row!(User32, "DrawTextExA", draw_text_ex_a, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
    row!(User32, "DrawTextExW", draw_text_ex_w, crate::frame::FirstUse::UNMEASURED, loads Unmeasured),
];

/// 二つの関数の引数。
type Args = (Hdc, Va, DataLength, Va, Flags, Va);

/// A 版か W 版か。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Width {
    Ansi,
    Wide,
}

impl Width {
    /// 終わりに書く API。
    const fn name(self) -> &'static str {
        match self {
            Self::Ansi => "DrawTextExA",
            Self::Wide => "DrawTextExW",
        }
    }
}

/// 長さ `count` の文字列の UTF-16 の並び。
///
/// # 契約
/// - 拒む: 読めないか長すぎる文字列、932 の ASCII でない A 版の文字列なら `End`
/// - 後: 長さが -1 なら 0 の前まで、他は長さの分 @test(sake::guests drawtextex::the_default_host_matches_windows)
fn units(ctx: &mut Ctx<'_, '_, User>, width: Width, text: u32, count: u32) -> Result<Vec<u16>, End> {
    match width {
        Width::Wide => read_text(ctx, text, count),
        Width::Ansi => {
            let bytes = caption::read(ctx, text, count)?;
            let code_page = ctx.core().code_page;
            if code_page == CodePage::Japanese && !bytes.is_ascii() {
                return Err(unsupported(width.name(), User32Case::Cp932DoubleByteOrUnmapped));
            }
            codepage::wide(&bytes, code_page).ok_or(unsupported(width.name(), User32Case::UnreadableDrawText))
        }
    }
}

/// DRAWTEXTPARAMS のある呼び出し。
///
/// # 契約
/// - 拒む: 測っていない旗、読めない構造体か長方形、書けない長方形か構造体、負の iTabLength、32 ビットに収まらない大きさ、[`units`] と [`measure`] の拒むもの
/// - 後: [`sake_user32_core::drawtextex`] の規則の答えと長方形と uiLengthDrawn @test(sake::guests drawtextex::the_default_host_matches_windows)
fn with_params(ctx: &mut Ctx<'_, '_, User>, width: Width, (dc, text, count, rect, flags, at): Args) -> Result<Reply, End> {
    let api = width.name();
    let (dc, text, count, rect) = (dc.0, text.get(), count.0, rect.get());
    let read = drawtextex::flags(flags.0).ok_or(unsupported(api, User32Case::UnmeasuredDrawTextFlags))?;
    let mut raw = [0u8; SIZE as usize];
    abi::read_into(ctx.core().process, ctx.env(), at, &mut raw).or_unsupported(api, User32Case::UnreadableDrawText)?;
    let Some(params) = drawtextex::params(raw) else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    let (line, average) = text_cell(ctx, api, dc)?;
    if count == 0 {
        return Ok(Reply::Return(u32::from(width == Width::Wide)));
    }
    let too_long = || unsupported(api, User32Case::DrawTextTooLong);
    let margins = params.margins.ok_or_else(too_long)?;
    let step = drawtextex::tab_step(average, read.tab_stops.then_some(params.tab)).ok_or_else(too_long)?;
    let place = ctx.at();
    let Ok([left, top, limit, _]) = read_rect_16(ctx.core().process, ctx.env(), place, rect)? else { return Err(unsupported(api, User32Case::UnreadableRect)) };
    let room = if read.wraps {
        let width = width_between(Point { x: left, y: limit }).and_then(|width| drawtextex::room(width, margins)).ok_or_else(too_long)?;
        if width <= 0 {
            return Ok(Reply::Return(1));
        }
        Some(width)
    } else {
        None
    };
    let units = units(ctx, width, text, count)?;
    if read.wraps && units.is_empty() {
        return Err(unsupported(api, User32Case::UnmeasuredDrawTextFlags));
    }
    let Measured { width: found, height, drawn } = match room {
        Some(room) => measure_wrapped(ctx, dc, &units, read.marks, (room, step))?,
        None => measure(ctx, dc, &units, read.marks, step)?,
    };
    let (height, answer) = if units.is_empty() { (0, 1) } else { (height, if height == 0 { line } else { height }) };
    let size = Size { width: drawtextex::widened(found, margins).ok_or_else(too_long)?, height };
    let bytes = box_at(Point { x: left, y: top }, size).ok_or_else(too_long)?.bytes();
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &bytes).or_unsupported(api, User32Case::UnwritableRect)?;
    let length = u32::try_from(units.len()).map_err(|_| too_long())?;
    abi::write_u32(ctx.core().process, ctx.env(), at.wrapping_add(DRAWN_AT), length).or_unsupported(api, User32Case::UnwritableRect)?;
    if drawn {
        needs::text_measured(ctx)?;
    }
    Ok(Reply::Return(answer.cast_unsigned()))
}

/// DrawTextExA。
///
/// # 契約
/// - 後: 構造体が NULL なら DrawTextA、他は [`with_params`] @test(sake::guests drawtextex::the_default_host_matches_windows)
fn draw_text_ex_a(ctx: &mut Ctx<'_, '_, User>, (dc, text, count, rect, flags, params): Args) -> Result<Reply, End> {
    if params.get() == 0 {
        return caption::draw_text_a(ctx, (dc, text, count, rect, flags));
    }
    with_params(ctx, Width::Ansi, (dc, text, count, rect, flags, params))
}

/// DrawTextExW。
///
/// # 契約
/// - 後: 構造体が NULL なら DrawTextW、他は [`with_params`] @test(sake::guests drawtextex::the_default_host_matches_windows)
fn draw_text_ex_w(ctx: &mut Ctx<'_, '_, User>, (dc, text, count, rect, flags, params): Args) -> Result<Reply, End> {
    if params.get() == 0 {
        return draw_text_w(ctx, (dc, text, count, rect, flags));
    }
    with_params(ctx, Width::Wide, (dc, text, count, rect, flags, params))
}
