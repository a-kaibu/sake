//! GetIconInfo。処理は [`sake_user32_core::iconinfo`]。ビットマップは gdi32 に作る。

use core::fmt::Debug;

use sake::end::End;
use sake::pe::Key;
use sake::win::{Core, Env};
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_geom::Size;
use sake_save::Save;
use sake_user32_core::cases::User32Case;
use sake_user32_core::cursors::IconSize;
use sake_user32_core::iconinfo::{self, GetIconInfo, MakeBitmaps, Reading, View};
use sake_user32_core::iconres::choose;

pub use sake_user32_core::iconinfo::{Colors, Planes};

use crate::User;
use crate::cursor::Hcursor;

/// カーソルの面を読む関数。
pub static APIS: [Api; 1] = [
    row!(User32, "GetIconInfo", step(view) GetIconInfo),
];

/// RT_ICON。
const RT_ICON: u16 = 3;
/// RT_GROUP_ICON。
const RT_GROUP_ICON: u16 = 14;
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

/// `handle` の、画像の並びが読む写し。読み込んだ資源のアイコンは、読み込んだ大きさに選んだ RT_ICON の像から作る
/// ([`iconinfo::resource`])。他は [`listed`]。
///
/// # Errors
/// [`listed`] の拒むハンドルと、読めない資源。
///
/// # 契約
/// - 拒む: [`listed`] の拒むもの、[`choose`] と [`iconinfo::resource`] の拒む組と像 @test(sake::guests listresicon::the_default_host_matches_windows)
/// - 後: 写し。無いハンドルなら `None` @test(sake::guests listresicon::the_default_host_matches_windows)
pub fn listed_loaded(core: &Core, env: &mut Env<'_>, user: &User, api: &'static str, handle: Hcursor) -> Result<Option<Planes>, End> {
    let refuse = |case| unsupported(api, case);
    let Some((module, name, size)) = user.cursors.icon_group(handle) else {
        return listed(user, handle).map_err(refuse);
    };
    let side = match size {
        IconSize::Default => 32,
        IconSize::Small => 16,
    };
    let mut bytes = |kind, name: &Key| {
        let found = super::rescursor::table_bytes(core, env, api, module, kind, name)?;
        found.map(|(_, bytes)| bytes).ok_or_else(|| refuse(User32Case::CursorImageForm))
    };
    let group = bytes(RT_GROUP_ICON, &name)?;
    let chosen = choose(&group, Size { width: side, height: side }).map_err(refuse)?;
    let image = bytes(RT_ICON, &Key::Id(chosen.id))?;
    iconinfo::resource(&image, side).map(Some).map_err(refuse)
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
