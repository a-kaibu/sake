//! CreateIconIndirect: ビットマップから、アイコンかカーソルを作る。
//!
//! 規則は全て Windows 実機 (guest/iconmade.golden) で測った。面は写すので、元のビットマップは消してよい。アイコンの熱点は渡した値でなく中央。
//! 色の面が無ければ、マスクの上の半分が AND、残りが XOR の面。白黒でないマスクは、白の画素だけが 1 になる。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_gdi32::Hgdi;
use sake_gdi32::draw::Grain;
use sake_save::Save;
use sake_user32_core::iconmake::{self, CopyBitmap, CreateIconIndirect, Plane};
use sake_user32_core::iconres::{View, create_icon_from_resource, create_icon_from_resource_ex};

use crate::User;

/// アイコンを作る関数。
pub static APIS: [Api; 3] = [
    row!(User32, "CreateIconIndirect", step(planes) CreateIconIndirect),
    row!(User32, "CreateIconFromResource", pure(makers) create_icon_from_resource),
    row!(User32, "CreateIconFromResourceEx", pure(makers) create_icon_from_resource_ex),
];

/// 資源の像から作る関数の借りる状態。
fn makers<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    View { icons: &mut user.cursors, guest: Guest::new(env, process) }
}

/// CreateIconIndirect の借りる状態。
fn planes<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> iconmake::View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    iconmake::View { cursors: &mut user.cursors, guest: Guest::new(env, process) }
}

impl Carry<User> for CopyBitmap {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<Plane>, N>, End> {
        let grain = if self.mono { Grain::Mono } else { Grain::Screen };
        let copied = super::needs::copied_bitmap(ctx, keep.api(), Hgdi(self.handle), grain)?;
        let plane = copied.map(|copied| Plane { width: copied.size.0, height: copied.size.1, pixels: copied.pixels });
        Ok(Carried::Now(plane, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Plane>, End> {
        Err(state("その場で済むビットマップの写しの頼みに、済んだ知らせが届いた"))
    }
}
