//! 視覚スタイルの部品の関数の表と、絵を gdi32 に描く頼みの運び方。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdi32::look::{Op, Picture};
use sake_gdi32::progress;
use sake_save::Save;
use sake_uxtheme_core::button::{Buttons, Draw, DrawBackground, Drawing, close_theme_data, open_theme_data, square};
use sake_winapi::guest::Guest;

use crate::uxtheme::{Uxtheme, needs};

/// 視覚スタイルの部品の関数。
pub static APIS: [Api; 3] = [
    api!(Uxtheme, "OpenThemeData", pure(buttons) open_theme_data),
    api!(Uxtheme, "CloseThemeData", pure(buttons) close_theme_data),
    api!(Uxtheme, "DrawThemeBackground", step(buttons) DrawBackground),
];

/// 視覚スタイルの部品の関数の借りるもの。
fn buttons<'a>(ctx: &'a mut Ctx<'_, '_, Uxtheme>) -> Buttons<'a> {
    let process = ctx.process();
    let (uxtheme, _, env) = ctx.parts();
    Buttons { guest: Guest::new(env, process), themes: &mut uxtheme.themes, open: &mut uxtheme.open }
}

impl Carry<Uxtheme> for Draw {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Uxtheme>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        const API: &str = "DrawThemeBackground";
        let mut ops = Vec::new();
        if let Some(clip) = self.clip {
            ops.push(Op::Within(needs::device(ctx, API, self.dc, clip)?));
        }
        let area = needs::device(ctx, API, self.dc, self.rect)?;
        let drawn = match self.drawing {
            Drawing::Button(sprite) => square(area).then(|| vec![Op::Picture(area, Picture::square(sprite))]),
            Drawing::Progress(part) => progress::ops(part, area),
        };
        let Some(drawn) = drawn else {
            return Ok(Carried::Now(false, keep));
        };
        ops.extend(drawn);
        needs::draw(ctx, API, self.dc, &ops)?;
        Ok(Carried::Now(true, keep))
    }

    fn received(_: Arrived<'_>) -> Result<bool, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}
