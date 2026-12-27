//! ペンの表の行と、GetObjectA のペン (LOGPEN)。作る規則は [`sake_gdi32_core::tools`]。
//!
//! 全て Windows 実機 (guest/stock.golden) で測った。ペンは LOGPEN の形 (線の種類、太さ、色) で持つ。
//! 作るときに Windows は線の種類 7 から 9 と幾何のペンの印 (PS_GEOMETRIC) を PS_SOLID (0) にし、負の太さを
//! 正にし、PS_NULL の色を 0 にする。色の上位のバイト (PALETTEINDEX・PALETTERGB と他の値) は変えない。
//! LOGPEN の太さの y は常に 0 (CreatePenIndirect の y は読まない)。

use sake_save::Save;
use sake_num::Clamped as _;
pub(super) use sake_gdi32_core::extpen::PS_GEOMETRIC;
pub use sake_gdi32_core::extpen::PS_NULL;
pub use sake_gdi32_core::tools::pen::{LOGPEN_LEN, Pen};
use sake_gdi32_core::tools::calls::{self, Making};
use sake_gdi32_core::tools::{Tool, Tools};
use crate::cases::Gdi32Case;
use sake::guest::Va;
use sake::win::abi::{self, Guest as _};

use super::{Hgdi, Object};
use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::error::WinError;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use crate::Gdi;

/// NULL_BRUSH の番号。
const NULL_BRUSH: u32 = 5;

/// ペンかフォントか色空間が消されたか。
///
/// DC に選んだまま DeleteObject したペンは、Windows では TRUE を返した後もペンのまま残り
/// (GetObjectType は 1)、もう一度の DeleteObject は FALSE (選ぶのをやめた後も同じ)。DeleteObject したフォントは選んで
/// いてもいなくても GetObjectType が 6 のまま残り、選べない (guest/fontselect.golden)。消した色空間も GetObjectType が 14 のまま残る
/// (guest/colorsp.golden)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Life {
    /// 使える。
    #[save(1)]
    Live,
    /// 消した。
    #[save(2)]
    Deleted,
}

/// ペンの関数。
pub static APIS: [Api; 3] = [
    api!(Gdi32, "CreatePen", pure(tools) calls::create_pen),
    api!(Gdi32, "CreatePenIndirect", pure(making) calls::create_pen_indirect),
    api!(Gdi32, "ExtCreatePen", pure(making) calls::ext_create_pen),
];

/// 道具を作る関数の借りる状態。
pub(super) fn making<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> Making<'a> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    Making { tools: gdi, guest: Guest::new(env, process) }
}

/// ハンドルを足すだけの関数の借りる状態。
pub(super) fn tools<'a>(ctx: &'a mut Ctx<'_, '_, Gdi>) -> &'a mut dyn Tools {
    ctx.dll_mut()
}

impl Tools for Gdi {
    fn add(&mut self, tool: Tool) -> Option<Hgdi> {
        self.insert(match tool {
            Tool::Pen(pen) => Object::Pen(pen),
            Tool::Brush(brush) => Object::Brush(brush),
        })
    }

    fn null_brush(&self) -> Hgdi {
        crate::stock(NULL_BRUSH)
    }
}

/// ペンの GetObject: LOGPEN を書く。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 出力先が NULL なら 16。大きさ 0 は ERROR_NOACCESS で 0。大きさが 16 より小さければ何も書かずに 0。他は LOGPEN の 16 バイトを書いて 16 (最後のエラーは変えない) @test(the_stock_scenario_translated_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Pen, u32, u32) -> Result<Reply, End>)]
pub(super) fn pen_object(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, pen: Pen, size: u32, out: u32) -> Result<Reply, End> {
    if pen.ext {
        // ExtCreatePen のペン (PS_NULL 以外): EXTLOGPEN。全体より小さい出力先は 0、足りれば書いて全体の長さ。
        let bytes = pen.extlogpen();
        let length = u32::clamped(bytes.len());
        if out == 0 {
            return Ok(Reply::Return(length));
        }
        if size < length {
            return Ok(Reply::Return(0));
        }
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(api, Gdi32Case::UnwritableOut)?;
        return Ok(Reply::Return(length));
    }
    if out == 0 {
        return Ok(Reply::Return(LOGPEN_LEN));
    }
    // 大きさ 0 の出力先は ERROR_NOACCESS (guest/objectw.golden の pen)。
    if size == 0 {
        return ctx.fail(WinError::EMPTY_PEN_ROOM, 0);
    }
    if size < LOGPEN_LEN {
        return Ok(Reply::Return(0));
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &pen.logpen()).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(LOGPEN_LEN))
}
