//! GDI で描いた文字の覚えを、旧い形の描く関数が残す口。処理は [`sake_gdi32_core::drawing::texts`]。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake_gdi32_core::drawing::texts::{self, Remembering};
use sake_gdi32_core::windowed::written::Written;
use sake_num::{Absent, OrAbsent as _};

use super::{Pixels, stopped};
use crate::surface::Area;
use crate::{Gdi, Surface};

pub(crate) use sake_gdi32_core::drawing::texts::around;

/// 面 `surface` (画素は `pixels`) の `area` に文字 `units` を描き終えた ([`texts::remember`])。
///
/// # 契約
/// - 拒む: [`texts::remember`] の拒むもの
/// - 後: ウィンドウのクライアントかビットマップの面なら覚える @test(sake-cli::cli the_agent_reads_the_screen_and_presses_buttons)
pub(crate) fn remember(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, surface: Surface, pixels: &Pixels, area: Area, units: Option<Vec<u16>>) -> Result<(), End> {
    let process = ctx.core().process;
    let (gdi, _, _, env) = ctx.layers();
    let mut guest = sake::win::step::Guest::new(env, process);
    texts::remember(gdi, &mut guest, (surface, pixels), area, units).map_err(|halt| stopped(api, halt))
}

impl Remembering for Gdi {
    fn memory_texts(&self, bitmap: crate::Hgdi) -> &[Written] {
        self.memory_texts.get(&bitmap).map(Vec::as_slice).absent(Absent::NotFound, &[])
    }

    fn memory_texts_mut(&mut self, bitmap: crate::Hgdi) -> &mut Vec<Written> {
        self.memory_texts.entry(bitmap).or_default()
    }
}

impl Gdi {
    /// ビットマップ `bitmap` の文字の覚えを捨てる。
    pub(crate) fn forget_texts(&mut self, bitmap: crate::Hgdi) {
        self.memory_texts.remove(&bitmap);
    }
}
