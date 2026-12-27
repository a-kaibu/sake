//! 帯の絵を DC に描く。何を描くかは [`sake_comctl32_core::toolbar::paint`] が決める。

use super::*;
use crate::imagelist::shaping;
use sake_comctl32_core::toolbar::paint::{Draw, Ground, Shade};
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::Rgb;
use sake_gdi32::{Gdi, Hgdi};
use sake_user32::syscolor::system_color;

/// 版 6 の区切りの二本の線は地に重ねる: 不透明度 115 の黒と、不透明度 77 の白 (先に掛けた 0xAARRGGBB。guest/toolbarshow6.golden の
/// 緑と青と面の色の地)。
const GROOVE_DARK: u32 = 0x7300_0000;
const GROOVE_LIGHT: u32 = 0x4D4D_4D4D;

/// 色の番号の色。
fn color(shade: Shade) -> Rgb {
    match shade {
        Shade::Face => system_color(15),
        Shade::Highlight => system_color(20),
        Shade::Light => system_color(22),
        // 区切りの色は [`filled`] が地に重ねる。文字と形には使わない。
        Shade::Shadow | Shade::GrooveDark | Shade::GrooveLight => system_color(16),
        Shade::DarkShadow => system_color(21),
        Shade::Text => system_color(18),
    }
}

/// 矩形 `area` を `shade` の色で塗る命令。区切りの線は地に重ねる。
///
/// # 契約
/// - 後: 版 6 の区切りの色は重ね、他は塗る @test(sake::guests toolbarpaint6::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows)
fn filled(area: sake_gdi32::surface::Area, shade: Shade) -> Op {
    match shade {
        Shade::GrooveDark => Op::Veil(area, GROOVE_DARK),
        Shade::GrooveLight => Op::Veil(area, GROOVE_LIGHT),
        Shade::Face | Shade::Highlight | Shade::Light | Shade::Shadow | Shade::DarkShadow | Shade::Text => Op::Fill(area, color(shade)),
    }
}

/// DC `dc` に `ops` を描く。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::draw`] の拒むもの
/// - 後: [`sake_gdi32::look::draw`] と同じ @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`sake_gdi32::look::draw`] に従う
fn put(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, ops: &[Op]) -> Result<(), End> {
    sake_gdi32::look::draw(&mut ctx.on::<Gdi>(), API, dc, ops)
}

/// DC の論理の矩形の、描く面の矩形。
///
/// # 契約
/// - 拒む: [`sake_gdi32::look::device`] の拒むもの
/// - 後: [`sake_gdi32::look::device`] と同じ @test(sake::guests toolbarpaint::the_default_host_matches_windows)
fn area(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, rect: [i32; 4]) -> Result<sake_gdi32::surface::Area, End> {
    sake_gdi32::look::device(&ctx.on::<Gdi>(), API, dc, rect)
}

/// 画像の形の画素を `shade` で塗る。
///
/// # 契約
/// - 拒む: [`shaping::silhouette`] と [`put`] の拒むもの
/// - 後: 形の画素だけが `shade` の色 @test(sake::guests toolbarpaint::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
fn shape(ctx: &mut Ctx<'_, '_, Comctl32>, dc: u32, image: (u32, u32), (at, shade): (sake_geom::Point<i32>, Shade)) -> Result<(), End> {
    let (width, covered) = shaping::silhouette(ctx, API, image)?;
    let mut ops = Vec::new();
    for run in sake_comctl32_core::toolbar::paint::runs(width, &covered) {
        ops.push(Op::Fill(area(ctx, dc, sake_comctl32_core::toolbar::paint::placed(run, at))?, color(shade)));
    }
    put(ctx, dc, &ops)
}

/// 面の色で塗る範囲。
#[derive(Clone, Copy, Debug)]
pub(super) enum Cover {
    /// DC の切り抜きの全体。
    Clip,
    /// 左上から帯のウィンドウの大きさ。
    Window,
}

/// DC `dc` を `cover` の範囲だけ面の色で塗る。
///
/// # 契約
/// - 拒む: 無いウィンドウ、DC でないハンドルなら `End`
/// - 後: 範囲が面の色 @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows)
pub(super) fn face(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, dc: u32, cover: Cover) -> Result<(), End> {
    let rect = match cover {
        Cover::Clip => [i32::from(i16::MIN), i32::from(i16::MIN), i32::from(i16::MAX), i32::from(i16::MAX)],
        Cover::Window => {
            let window = ctx.under().user.window(hwnd).ok_or(unsupported(API, Comctl32Case::ToolbarWindow))?.window;
            let (width, height) = window.size();
            let edge = |length| i32::try_from(length).map_err(|_| unsupported(API, Comctl32Case::ToolbarWindow));
            [0, 0, edge(width)?, edge(height)?]
        }
    };
    let fill = Op::Fill(area(ctx, dc, rect)?, color(Shade::Face));
    put(ctx, dc, &[fill])
}

/// WM_NCPAINT: CCS_NODIVIDER の無い帯は、非クライアントの上の 2 行に仕切り線を描く (guest/toolbarshow.golden)。
///
/// # 契約
/// - 拒む: 無いウィンドウ、描けない非クライアントなら `End`
/// - 後: 仕切り線を描いて 0 @test(sake::guests toolbarshow::the_default_host_matches_windows) @test(sake::guests toolbarshow6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描く途中の失敗
pub(super) fn frame(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<Reply, End> {
    bar(ctx.dll_mut(), hwnd)?;
    if sake_comctl32_core::toolbar::divided(window_style(ctx, hwnd)?) {
        let window = ctx.under().user.window(hwnd).ok_or(unsupported(API, Comctl32Case::ToolbarWindow))?.window;
        let width = i32::try_from(window.size().0).map_err(|_| unsupported(API, Comctl32Case::ToolbarWindow))?;
        let [upper, lower] = sake_comctl32_core::toolbar::notify::divider(width);
        let fills = [(upper, color(Shade::Shadow)), (lower, color(Shade::Highlight))];
        sake_user32::controls::fill_outside(&mut ctx.on::<User>(), Hwnd(hwnd), &fills)?;
    }
    Ok(Reply::Return(0))
}

/// 帯のクライアントの大きさ。
///
/// # 契約
/// - 拒む: 無いウィンドウなら `End`
/// - 後: 大きさ @test(sake::guests toolbarshow::the_default_host_matches_windows)
pub(super) fn client(ctx: &Ctx<'_, '_, Comctl32>, hwnd: u32) -> Result<sake_geom::Size<i32>, End> {
    let refuse = || unsupported(API, Comctl32Case::ToolbarMessage);
    let (width, height) = sake_user32::screen::client_size(&ctx.under().user, Hwnd(hwnd)).ok_or_else(refuse)?;
    Ok(sake_geom::Size { width: i32::try_from(width).map_err(|_| refuse())?, height: i32::try_from(height).map_err(|_| refuse())? })
}

/// DC `dc` に帯のボタンを描く。
///
/// # 契約
/// - 拒む: 記録していないボタンの状態と様式、CreateToolbarEx の Windows の画像の帯、DC でないハンドルなら `End`
/// - 後: 帯を DC に描く。DC に選んでいるフォントは変えない @test(sake::guests toolbarpaint::the_default_host_matches_windows) @test(sake::guests toolbarpaint6::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 前のものを描いた後で止まる
pub(super) fn painted(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, dc: u32, ground: Ground) -> Result<(), End> {
    let refuse = || unsupported(API, Comctl32Case::ToolbarMessage);
    let style = window_style(ctx, hwnd)?;
    let client = client(ctx, hwnd)?;
    let held = bar(ctx.dll_mut(), hwnd)?;
    let (images, font) = (held.state.images, held.font);
    let draws = held.state.paint(style, client, ground).ok_or_else(refuse)?;
    let texts: Vec<Option<Vec<u8>>> = held.state.buttons.iter().map(|button| button.label.as_ref().map(|label| label.text.clone())).collect();
    let before = ctx.on::<Gdi>().dll_mut().lend_font(Hgdi(dc), font).ok_or_else(refuse)?;
    for draw in draws {
        match draw {
            Draw::Fill(rect, shade) => {
                let fill = filled(area(ctx, dc, [rect.left, rect.top, rect.right, rect.bottom])?, shade);
                put(ctx, dc, &[fill])?;
            }
            Draw::Image { index, at } => shaping::draw_clear(ctx, API, (images, index), (dc, (at.x, at.y)))?,
            Draw::Shape { index, at, shade } => shape(ctx, dc, (images, index), (at, shade))?,
            Draw::Label { button, at, shade } => {
                let start = area(ctx, dc, [at.x, at.y, at.x, at.y])?;
                let text = texts.get(button).cloned().flatten().ok_or_else(refuse)?;
                // 無効の文字は白黒の画素で写る。
                let smoothing = if shade == Shade::Text { Smoothing::Font } else { Smoothing::Never };
                put(ctx, dc, &[Op::Text((start.left, start.top), text, color(shade), smoothing)])?;
            }
        }
    }
    ctx.on::<Gdi>().dll_mut().restore_font(Hgdi(dc), before);
    Ok(())
}
