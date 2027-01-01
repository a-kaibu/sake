//! DrawIconEx・DrawIcon と、シェルが取り出すフォルダーのアイコン。描く処理は [`sake_user32_core::icondraw`]。

use core::fmt::Debug;

use sake::end::End;
use sake::pe::Key;
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdi32::Hgdi;
use sake_gdi32::surface::Depth;
use sake_geom::Point;
use sake_save::Save;
use sake_user32_core::cursors::Picture;
use sake_user32_core::control::calc::dib_bit_count;
use sake_user32_core::icon::{Faces, dib_faces, icon_image, shaded};
use sake_user32_core::icondraw::{Art, Draw, Paint, Plain, Sizing, View};

use super::User;
use crate::cases::User32Case;
use super::cursor::{Hcursor, Mono};
use super::icons::shared_icons_and_cursors;

/// アイコンを描く関数。
pub static APIS: [Api; 2] = [row!(User32, "DrawIconEx", step(view) Draw<Sizing>), row!(User32, "DrawIcon", step(view) Draw<Plain>)];

/// シェルのフォルダーの、共有でない新しいアイコンを作る (shell32 の ExtractIconA)。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 次の奇数のハンドル @test(sake::guests seldir::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::translated guest::cursor::the_translated_run_matches_windows)
pub fn extract_folder(user: &mut User) -> Option<Hcursor> {
    user.cursors.create_icon(Picture::Folder)
}

/// 32x32 の白黒の面 (AND と XOR、行は 4 バイト) の絵。
fn mono32([and, xor]: [Vec<u8>; 2]) -> Mono {
    Mono { size: (32, 32), planes: [and, xor] }
}

/// モジュール `module` の資源のアイコンの組 `name` から、共有でない新しいアイコンを作る (shell32 の ExtractIconA)。`planes` は描ける
/// 像 (32x32 の白黒) の AND と XOR の面。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 次の奇数のハンドル @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests iconnumbers::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::translated guest::cursor::the_translated_run_matches_windows)
pub fn extract_resource(user: &mut User, module: u32, name: sake::pe::Key, planes: Option<[Vec<u8>; 2]>) -> Option<Hcursor> {
    user.cursors.create_icon(Picture::Resource(module, name, planes.map(mono32)))
}

/// ファイルから取り出した、共有でない新しいアイコンを作る (shell32 の ExtractIconA)。`planes` は描ける像の AND と XOR の面。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 次の奇数のハンドル @test(sake::guests iconnumbers::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::guests iconnumbers::the_default_host_matches_windows)
pub fn extract_file(user: &mut User, planes: Option<[Vec<u8>; 2]>) -> Option<Hcursor> {
    user.cursors.create_icon(Picture::Extracted(planes.map(mono32)))
}

/// DrawIcon と DrawIconEx の借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> View<'a> {
    let user = ctx.dll_mut();
    View { cursors: &user.cursors, made: &user.caption_icons, shared: shared_icons_and_cursors() }
}

impl Carry<User> for Paint {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<(), N>, End> {
        let faces = match &self.art {
            Art::Kept(_) => None,
            Art::Loaded { module, name } => Some(loaded_faces(ctx, keep.api(), (*module, name), User32Case::UnmeasuredIconPicture)?),
        };
        super::needs::merge(ctx, keep.api(), Hgdi(self.dc), ((self.x, self.y), (self.size.width, self.size.height)), |(x, y), old| match &faces {
            Some(faces) => shaded(faces, Point { x, y }, old),
            None => self.pixel(Point { x, y }, old),
        })?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済むアイコンを描く頼みに、済んだ知らせが届いた"))
    }
}

/// RT_ICON。
const RT_ICON: u16 = 3;
/// RT_GROUP_ICON。
const RT_GROUP_ICON: u16 = 14;

/// モジュールの資源のアイコンの組 `group` の、色の一番多い 32x32 の像の面。扱えないものは `case`。
///
/// # 契約
/// - 拒む: 32x32 の像の無い組、読めない像、白黒・16 色・256 色でない DIB なら `End`
/// - 後: 色の一番多い 32x32 の像の面 @test(sake::guests staticicon::the_default_host_matches_windows) @test(sake::guests iconcolor::the_default_host_matches_windows)
pub(crate) fn loaded_faces(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (module, group): (u32, &Key), case: User32Case) -> Result<Faces, End> {
    let refuse = || unsupported(api, case);
    let bytes = |ctx: &mut Ctx<'_, '_, User>, kind: u16, name: &Key| {
        let (_, core, env) = ctx.parts();
        Ok::<_, End>(crate::rescursor::table_bytes(core, env, api, module, kind, name)?.map(|(_, bytes)| bytes))
    };
    let group = bytes(ctx, RT_GROUP_ICON, group)?.ok_or_else(refuse)?;
    let id = icon_image(&group).map_err(|_| refuse())?;
    let image = bytes(ctx, RT_ICON, &Key::Id(id))?.ok_or_else(refuse)?;
    let depth = dib_bit_count(&image).and_then(Depth::from_bits).ok_or_else(refuse)?;
    dib_faces(&image, depth).map_err(|_| refuse())
}
