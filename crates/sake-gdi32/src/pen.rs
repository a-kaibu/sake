//! ペンの表の行と、GetObjectA のペン (LOGPEN)。作る規則は [`sake_gdi32_core::tools`]。
//!
//! 全て Windows 実機 (guest/stock.golden) で測った。ペンは LOGPEN の形 (線の種類、太さ、色) で持つ。
//! 作るときに Windows は線の種類 7 から 9 と幾何のペンの印 (PS_GEOMETRIC) を PS_SOLID (0) にし、負の太さを
//! 正にし、PS_NULL の色を 0 にする。色の上位のバイト (PALETTEINDEX・PALETTERGB と他の値) は変えない。
//! LOGPEN の太さの y は常に 0 (CreatePenIndirect の y は読まない)。

pub use sake_gdi32_core::extpen::PS_NULL;
pub use sake_gdi32_core::tools::pen::{LOGPEN_LEN, Pen};
use sake_gdi32_core::tools::calls::{self, Making};
use sake_gdi32_core::tools::{Tool, Tools};

use super::{Hgdi, Object};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use crate::Gdi;

/// NULL_BRUSH の番号。
const NULL_BRUSH: u32 = 5;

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
