//! GetIconInfo。処理は [`sake_user32_core::iconinfo`]。ビットマップは gdi32 に作る。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake_user32_core::cases::User32Case;
use sake_user32_core::iconinfo::{self, GetIconInfo, MakeBitmaps, Reading, View};

pub use sake_user32_core::iconinfo::{Colors, Planes};

use crate::User;
use crate::cursor::Hcursor;

/// カーソルの面を読む関数。
pub static APIS: [Api; 1] = [
    row!(User32, "GetIconInfo", step(view) GetIconInfo),
];

/// IDC_ARROW。
const IDC_ARROW: u32 = 32512;

/// ハンドル `handle` のカーソルの写し ([`iconinfo::copied`])。comctl32 のイメージの一覧も使う。
///
/// # Errors
/// [`iconinfo::copied`] の拒むハンドル。
///
/// # 契約
/// - 拒む: [`iconinfo::copied`] の拒むもの @test(sake::guests iconlist::the_default_host_matches_windows)
/// - 後: 写し。無いハンドルなら `None` @test(sake::guests iconinfo::the_default_host_matches_windows)
pub fn copied(user: &User, handle: Hcursor) -> Result<Option<Planes>, User32Case> {
    iconinfo::copied(&reading(user), handle)
}

/// `handle` の、画像の並びが読む写し ([`iconinfo::listed`])。
///
/// # 契約
/// - 拒む: [`iconinfo::listed`] の拒むもの @test(sake::guests iconlist::the_default_host_matches_windows)
/// - 後: 写し。無いハンドルなら `None` @test(sake::guests tabicon::the_default_host_matches_windows)
pub fn listed(user: &User, handle: Hcursor) -> Result<Option<Planes>, User32Case> {
    iconinfo::listed(&reading(user), handle)
}

/// `user` のアイコンを置く表。gdiplus が使う。
///
/// # 契約
/// - 後: 渡した user32 の状態の表 @test(sake::guests gdiphbi::the_default_host_matches_windows)
pub fn icon_table(user: &mut User) -> &mut dyn sake_user32_core::iconres::Icons {
    &mut user.cursors
}

/// `user` のカーソルの面を読む状態。gdiplus も使う。
///
/// # 契約
/// - 後: 渡した user32 の状態の表 @test(sake::guests gdiphic::the_default_host_matches_windows)
#[must_use]
pub fn reading(user: &User) -> Reading<'_> {
    Reading { cursors: &user.cursors, made: &user.caption_icons, shared: super::icons::shared_icons_and_cursors(), arrow: Hcursor(super::icons::system_cursor(IDC_ARROW)) }
}

fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    let user: &User = user;
    View { reading: reading(user), guest: Guest::new(env, process) }
}

impl Carry<User> for MakeBitmaps {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<[u32; 2], N>, End> {
        let mask = super::needs::mono_bitmap(ctx, self.width, self.tall, self.mask)?;
        let color = match self.colors {
            Colors::None => 0,
            Colors::Drawn(pixels) => super::needs::packed_bitmap(ctx, self.width, self.height, pixels)?,
            Colors::Artwork => super::needs::artwork_bitmap(ctx, self.width, self.height)?,
        };
        Ok(Carried::Now([mask, color], keep))
    }

    fn received(_: Arrived<'_>) -> Result<[u32; 2], End> {
        Err(state("その場で済むビットマップの頼みに、済んだ知らせが届いた"))
    }
}
