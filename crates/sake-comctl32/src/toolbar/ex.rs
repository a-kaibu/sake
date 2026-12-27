//! `CreateToolbarEx`。CreateWindowExW で帯を作り、ボタンと Windows の画像の番号を置く。

use super::*;
use sake::win::api::{Api, api};
use sake::win::args::{Flags, Hinstance, Number};
use sake_comctl32_core::toolbar::Request;

/// WS_CHILD。
const WS_CHILD: u32 = 0x4000_0000;
/// 作るときの幅と高さ (CCS_NORESIZE の帯はこの大きさのまま。guest/toolbarex.golden)。
const WIDTH: u32 = 100;
const HEIGHT: u32 = 30;
/// ボタンの数の上限。
const LIMIT: u32 = 0x1000;

/// comctl32 の帯の関数。
pub(crate) static APIS: [Api; 1] = [api!(Comctl32, "CreateToolbarEx", create_toolbar_ex)];

/// CreateToolbarEx の引数 (親・様式・番号・画像の数・モジュール・画像・ボタン・ボタンの数・ボタンの幅と高さ・画像の幅と高さ・TBBUTTON の大きさ)。
type Arguments = (Hwnd, Flags, Number, Number, Hinstance, Number, Va, Number, Number, Number, Number, Number, Number);

/// 窓ができた後に置くもの。
#[derive(Clone, Copy, Debug, Save)]
pub struct Pending {
    /// TBBUTTON の配列。
    #[save(1)]
    list: u32,
    /// ボタンの数。
    #[save(2)]
    count: u32,
    /// Windows の画像の番号。
    #[save(3)]
    images: u32,
}

/// `CreateToolbarEx`。
///
/// # 契約
/// - 拒む: [`toolbar::system_images`] の拒む引数と、多すぎるボタンなら `End`
/// - 後: ToolbarWindow32 の子を作り、ボタンを置いてそのハンドルを返す @test(sake::guests toolbarex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — クラスを登録した後で作れない
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, Arguments) -> Result<Reply, End>)]
fn create_toolbar_ex(ctx: &mut Ctx<'_, '_, Comctl32>, (parent, style, id, _bitmaps, instance, bitmap, list, count, cx, cy, width, height, size): Arguments) -> Result<Reply, End> {
    let default_sizes = [cx.0, cy.0, width.0, height.0] == [0; 4];
    let request = Request { instance: instance.0, bitmap: bitmap.0, size: size.0, default_sizes };
    let images = toolbar::system_images(&request).ok_or(unsupported(API, Comctl32Case::ToolbarCreation))?;
    if count.0 > LIMIT {
        return Err(unsupported(API, Comctl32Case::ToolbarCreation));
    }
    let class = sake_user32::controls::toolbar_atom(&mut ctx.on::<User>())?;
    let pending = Pending { list: list.get(), count: count.0, images };
    let args = vec![0, u32::from(class), 0, style.0 | WS_CHILD, 0, 0, WIDTH, HEIGHT, parent.0, id.0, 0, 0];
    user32(ctx, "CreateWindowExW", args, Stage::Created(pending))
}

/// CreateWindowExW が戻った: ボタンと画像を置いて、大きさを決め直して帯を返す。
///
/// # 契約
/// - 拒む: 読めないボタンか、文字のあるボタンなら `End`
/// - 後: 作れなければ 0、他はボタンを置いて帯のハンドル @test(sake::guests toolbarex::the_default_host_matches_windows)
pub(super) fn created(ctx: &mut Ctx<'_, '_, Comctl32>, pending: Pending, hwnd: u32) -> Result<Reply, End> {
    if hwnd == 0 {
        return Ok(Reply::Return(0));
    }
    let mut added = Vec::new();
    for index in 0..pending.count {
        let words = match ctx.read_or_raise::<[u32; 5]>(Va::new(toolbar::button_at(toolbar::Slot { list: pending.list, index })))? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        let toolbar::Read { button, string } = toolbar::read(&words);
        if string != 0 {
            return Err(unsupported(API, Comctl32Case::ToolbarCreation));
        }
        added.push(button);
    }
    let state = &mut bar(ctx.dll_mut(), hwnd)?.state;
    state.sized = true;
    state.system = Some(pending.images);
    state.buttons.extend(added);
    settle(ctx, hwnd, Counted::Images, hwnd)
}
