//! 帯の作成とボタン・画像の並び・長方形。

use super::*;
use sake::win::kernel32::codepage;
use sake_comctl32_core::toolbar::Label;
use sake_gdi32::Hgdi;

/// iString がこれより小さければ文字の番号。
const STRING_INDEX_LIMIT: u32 = 0x1_0000;
/// ボタンの文字の長さの上限。
const LIMIT: usize = 0x7FFF;

/// WM_CREATE: 状態を作り、様式を足して、親に WM_NOTIFYFORMAT を送る。
///
/// # 契約
/// - 拒む: 記録していない様式か、親の無い帯か、読めない CREATESTRUCT なら `End`
/// - 後: 状態を覚え、親の知らせが戻ったら大きさを決めて 0 @test(sake::guests toolbar::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 書体を作った後で止まる
pub(super) fn create(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, structure: u32) -> Result<Reply, End> {
    let creating::Creating { style, version6 } = match creating::creating(ctx, structure)? {
        Ok(creating) => creating,
        Err(reply) => return Ok(reply),
    };
    let own = toolbar::style(style).ok_or(unsupported(API, Comctl32Case::ToolbarStyle))?;
    let window = ctx.under_mut().user.windows.get_mut(Hwnd(hwnd)).ok_or(unsupported(API, Comctl32Case::ToolbarWindow))?;
    let styles = toolbar::Styles { window: window.style, own, created: style };
    window.style = toolbar::added(styles);
    let sake_user32::Family::Child { parent, .. } = window.family else {
        return Err(unsupported(API, Comctl32Case::ToolbarWindow));
    };
    let font = sake_user32::controls::create(&mut ctx.on::<User>())?;
    let state = Toolbar { version6, ..Toolbar::default() };
    ctx.dll_mut().toolbars.insert(hwnd, Bar { state, font: font.0, lent: false, style: toolbar::told(styles) });
    user32(ctx, "SendMessageW", vec![parent.0, super::proc::NOTIFY_FORMAT, hwnd, super::proc::NOTIFY_QUERY], Stage::Notified(hwnd))
}

/// WM_NCCALCSIZE: 仕切り線の分だけ上を縮める。
///
/// # 契約
/// - 拒む: 読み書きできない番地なら `End`
/// - 後: CCS_NODIVIDER でなければ長方形の上を 2 増やして 0 @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn frame(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, rect: u32) -> Result<Reply, End> {
    if !toolbar::divided(window_style(ctx, hwnd)?) {
        return Ok(Reply::Return(0));
    }
    let words = match ctx.read_or_raise::<[u32; 4]>(Va::new(rect))? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    let [left, top, right, bottom] = words;
    let framed = toolbar::framed(sake_geom::Rect { left, top, right, bottom });
    write(ctx, rect, [framed.left, framed.top, framed.right, framed.bottom])?;
    Ok(Reply::Return(0))
}

/// TB_SETIMAGELIST: 画像の並びを替えて、前のものを返す。
///
/// # 契約
/// - 拒む: 無い画像の並びなら `End`
/// - 後: 前の並びを返す (帯の大きさは変えない) @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn images(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, list: u32) -> Result<Reply, End> {
    let image = if list == 0 { None } else { Some(crate::imagelist::image_size(ctx.dll(), list).ok_or(unsupported(API, Comctl32Case::ToolbarImages))?) };
    let state = &mut bar(ctx.dll_mut(), hwnd)?.state;
    let before = state.images;
    state.images = list;
    state.image = image;
    Ok(Reply::Return(before))
}

/// TB_ADDBUTTONSW: `count` 個の TBBUTTON を並びの終わりに足す。
///
/// # 契約
/// - 拒む: TB_BUTTONSTRUCTSIZE の前、番号の文字、ANSI にできない文字、読めない番地なら `End`
/// - 後: ボタンを足して画像の高さに大きさを決め、TRUE @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn add(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, count: u32, list: u32) -> Result<Reply, End> {
    let (sized, font) = {
        let bar = bar(ctx.dll_mut(), hwnd)?;
        (bar.state.sized, bar.font)
    };
    if !sized {
        return Err(unsupported(API, Comctl32Case::ToolbarMessage));
    }
    let mut added = Vec::new();
    for index in 0..count {
        let words = match ctx.read_or_raise::<[u32; 5]>(Va::new(toolbar::button_at(toolbar::Slot { list, index })))? {
            Ok(words) => words,
            Err(reply) => return Ok(reply),
        };
        let toolbar::Read { mut button, string } = toolbar::read(&words);
        button.label = match string {
            0 => None,
            1..STRING_INDEX_LIMIT => return Err(unsupported(API, Comctl32Case::ToolbarMessage)),
            _ => match label(ctx, Hgdi(font), string)? {
                Ok(label) => Some(label),
                Err(reply) => return Ok(reply),
            },
        };
        added.push(button);
    }
    bar(ctx.dll_mut(), hwnd)?.state.buttons.extend(added);
    settle(ctx, hwnd, Counted::Images, TRUE)
}

/// 番地 `string` の W の文字と、その寸法。
///
/// # 契約
/// - 拒む: 長すぎる文字か ANSI にできない文字なら `End`
/// - 後: 文字と寸法。読めなければ access violation の答え @test(sake::guests toolbar::the_default_host_matches_windows)
fn label(ctx: &mut Ctx<'_, '_, Comctl32>, font: Hgdi, string: u32) -> Result<Result<Label, Reply>, End> {
    let at = ctx.at();
    let units = match abi::read_wide(ctx.core().process, ctx.env(), Va::new(string), LIMIT).or_raise(at)? {
        Ok(Some(units)) => units,
        Ok(None) => return Err(unsupported(API, Comctl32Case::ToolbarMessage)),
        Err(reply) => return Ok(Err(reply)),
    };
    let text = codepage::ansi(units.units(), ctx.core().code_page).ok_or(unsupported(API, Comctl32Case::ToolbarMessage))?;
    let (width, height) = sake_user32::controls::size(&mut ctx.on::<User>(), API, font, &text)?;
    Ok(Ok(Label { text, size: sake_geom::Size { width, height } }))
}

/// TB_GETITEMRECT: `index` 番目のボタンの長方形を `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 範囲の外か書けない番地なら `End`
/// - 後: 長方形を書いて TRUE @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn item(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32, out: u32) -> Result<Reply, End> {
    let style = window_style(ctx, hwnd)?;
    let items = bar(ctx.dll_mut(), hwnd)?.state.items(toolbar::flat(style));
    let rect = items.get(sake::guest::host_len(index)).ok_or(unsupported(API, Comctl32Case::ToolbarMessage))?;
    write(ctx, out, [rect.left, rect.top, rect.right, rect.bottom].map(i32::cast_unsigned))?;
    Ok(Reply::Return(TRUE))
}

/// TB_GETBUTTON: `index` 番目のボタンの TBBUTTON を `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 範囲の外、文字のあるボタン、書けない番地なら `End`
/// - 後: 5 語を書いて TRUE @test(sake::guests toolbarex::the_default_host_matches_windows)
pub(super) fn button(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, index: u32, out: u32) -> Result<Reply, End> {
    let found = bar(ctx.dll_mut(), hwnd)?.state.buttons.get(sake::guest::host_len(index)).and_then(toolbar::words);
    let words = found.ok_or(unsupported(API, Comctl32Case::ToolbarMessage))?;
    let bytes: Vec<u8> = sake::guest::le_bytes(&words);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(API, Comctl32Case::ToolbarMessage)?;
    Ok(Reply::Return(TRUE))
}

/// TB_GETMAXSIZE: 全てのボタンの大きさを `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 書けない番地なら `End`
/// - 後: 幅と高さを書いて TRUE @test(sake::guests toolbar::the_default_host_matches_windows)
pub(super) fn maximum(ctx: &mut Ctx<'_, '_, Comctl32>, hwnd: u32, out: u32) -> Result<Reply, End> {
    let size = bar(ctx.dll_mut(), hwnd)?.state.max_size();
    let bytes: Vec<u8> = sake::guest::le_bytes(&[size.width.cast_unsigned(), size.height.cast_unsigned()]);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(API, Comctl32Case::ToolbarMessage)?;
    Ok(Reply::Return(TRUE))
}

/// `out` に 4 語を書く。
///
/// # 契約
/// - 拒む: 書けない番地なら `End`
/// - 後: 4 語を書く @test(sake::guests toolbar::the_default_host_matches_windows)
fn write(ctx: &mut Ctx<'_, '_, Comctl32>, out: u32, words: [u32; 4]) -> Result<(), End> {
    let bytes: Vec<u8> = sake::guest::le_bytes(&words);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(API, Comctl32Case::ToolbarMessage)
}
