//! DrawIconEx・DrawIcon と、シェルが取り出すフォルダーのアイコン。描く処理は [`sake_user32_core::icondraw`]。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_gdi32::Hgdi;
use sake_save::Save;
use sake_user32_core::cursors::Picture;
use sake_user32_core::icondraw::{Draw, Paint, Plain, Sizing, View};

use super::User;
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
        super::needs::merge(ctx, keep.api(), Hgdi(self.dc), ((self.x, self.y), (self.size.width, self.size.height)), |(x, y), old| self.pixel(sake_geom::Point { x, y }, old))?;
        Ok(Carried::Now((), keep))
    }

    fn received(_: Arrived<'_>) -> Result<(), End> {
        Err(state("その場で済むアイコンを描く頼みに、済んだ知らせが届いた"))
    }
}
