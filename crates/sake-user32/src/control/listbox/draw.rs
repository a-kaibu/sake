//! 一覧のクライアントと縦の棒の絵。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing};
use sake_gdi32::surface::Rgb;
use sake_user32_core::listbox::{Scene, Scrolled, Stroke, bar_area, scroll_bar, strokes};

use super::{rows, standard};

use crate::syscolor::{Color, rgb};
use crate::{Family, Hwnd, User, needs};

/// 親の答え `brush` を受けて、一覧 `hwnd` を DC `dc` に描き、縦の棒があれば棒も描いて画面へ見せる。
///
/// # 契約
/// - 拒む: 描けないフォントか、棒を描く DC を作れなければ `End`
/// - 後: 項目と選びと印の絵と棒 @test(sake::guests listplain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 描いた後で止まる
pub(crate) fn draw(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi, brush: Hgdi) -> Result<(), End> {
    let Some(window) = ctx.dll().window(hwnd.0) else { return Ok(()) };
    let (size, font) = (window.client().size(), super::font(ctx.dll(), hwnd)?);
    let focused = ctx.dll().queues.get(&window.thread).is_some_and(|queue| queue.focus.hwnd() == Some(hwnd));
    let found = standard(ctx.dll(), hwnd)?;
    let marked = focused && found.caret() && !ctx.dll().marks.cues(hwnd).focus;
    let scene = Scene { list: &found.list, height: found.height, size: sake_geom::Size { width: size.0, height: size.1 }, marked };
    let ops: Vec<Op> = strokes(&scene).into_iter().map(|stroke| match stroke {
        Stroke::Back(area) => Op::Brush(area, brush),
        Stroke::Band(area) => Op::Fill(area, rgb(Color::Highlight)),
        Stroke::Label { at, text, chosen } => Op::Text(at, text.to_vec(), rgb(if chosen { Color::HighlightText } else { Color::WindowText }), Smoothing::Font),
        Stroke::Mark(area) => Op::Dots(area, Rgb { red: 0xFF, green: 0xFF, blue: 0xFF }),
    }).collect();
    needs::select_font(ctx, dc, font);
    needs::draw_look(ctx, dc, &ops)?;
    frame(ctx, hwnd)?;
    needs::present(ctx, hwnd);
    Ok(())
}

/// 一覧 `hwnd` の非クライアント (縁と縦の棒) を描く。
///
/// # 契約
/// - 拒む: 子でない一覧は内部の不変条件の違反、DC を作れなければ `End`
/// - 後: WS_EX_CLIENTEDGE ならくぼんだ縁、WS_VSCROLL なら棒の地とつまみ @test(sake::guests listplain::the_default_host_matches_windows)
pub(super) fn frame(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<(), End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("一覧のウィンドウが無い"))?;
    let Family::Child { parent, .. } = window.family else { return Err(state("子でない一覧")) };
    let outer = ctx.dll().window(parent.0).ok_or(state("一覧の親が無い"))?.client();
    let origin = sake_geom::Point { x: outer.left, y: outer.top };
    let whole = sake_user32_core::listbox::relative_area(window.window, origin);
    let client = sake_user32_core::listbox::relative_area(window.client(), origin);
    let (style, edged) = (window.style, window.ex_style & crate::control::WS_EX_CLIENTEDGE != 0);
    let mut ops = Vec::new();
    if edged {
        crate::control::look::sunken(&mut ops, whole);
    }
    if sake_user32_core::listbox::has_bar(style) {
        let visible = rows(ctx.dll(), hwnd)?;
        let found = standard(ctx.dll(), hwnd)?;
        let fills = scroll_bar(bar_area(client), Scrolled { total: found.list.items().len(), page: visible, first: found.list.top() });
        ops.extend(fills.into_iter().map(|(area, color)| {
            let [red, green, blue, _] = color.to_le_bytes();
            Op::Fill(area, Rgb { red, green, blue })
        }));
    }
    if ops.is_empty() {
        return Ok(());
    }
    let dc = needs::frame_dc(ctx, hwnd, whole)?;
    needs::draw_look(ctx, dc, &ops)?;
    needs::discard_dc(ctx, dc);
    Ok(())
}
