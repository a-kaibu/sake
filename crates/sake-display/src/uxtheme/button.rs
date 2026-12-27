//! 視覚スタイルのボタンの部品の絵 (uxtheme の `OpenThemeData`・`CloseThemeData`・`DrawThemeBackground`)。
//!
//! 日本語版 Windows 実機 (808、guest/themebtn.ja-golden、Common-Controls 6 の manifest のあるプロセス) で測った規則:
//! - OpenThemeData (ウィンドウ、"Button") は 0 でないハンドルを返して最後のエラーを 0 にする。閉じる前にもう一度開けば同じハンドル。
//!   テーマに無いクラスは NULL で、最後のエラーは HRESULT の 0x80070490 (ERROR_NOT_FOUND)。
//! - CloseThemeData と DrawThemeBackground は S_OK で、最後のエラーを変えない。
//! - 部品 2 (ラジオ) の状態 1〜8 と部品 3 (チェック) の状態 1〜12 は、13 × 13 の長方形に、地に重ねる絵 ([`radio`]・[`check`]) を描く。
//!   切り取りの長方形があればその中だけ、NULL なら全て。

mod check;
mod radio;
#[cfg(kani)]
mod proofs;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, read_rect_16, unsupported};
use sake::win::args::{EnumNumber, Hdc, Htheme, TextIn, Wide};
use crate::uxtheme::cases::UxthemeCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_gdi32::look::{Op, Picture};
use sake_gdi32::progress::{self, Part};
use sake_gdi32::sprite::Sprite;
use sake_gdi32::surface::Area;
use sake::win::args::Hwnd;
use crate::uxtheme::{Uxtheme, needs};

/// 視覚スタイルの部品の関数。
pub static APIS: [Api; 3] = [
    api!(Uxtheme, "OpenThemeData", portable open_theme_data),
    api!(Uxtheme, "CloseThemeData", portable close_theme_data),
    api!(Uxtheme, "DrawThemeBackground", portable draw_theme_background),
];

/// "Button" のテーマのハンドル。値はどれでも (0 でないことと、開いている間は同じことだけを測った)。
const BUTTON: u32 = 0x0001_0001;
/// "Progress" のテーマのハンドル。値はどれでも (0 でないことだけを測った)。
const PROGRESS: u32 = 0x0001_0002;
/// 測った長方形の一辺。
const SIDE: i64 = 13;
/// S_OK。
const S_OK: u32 = 0;
/// クラスの名前の長さの上限。
const NAME_LIMIT: usize = 260;

/// テーマに在るクラス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Theme {
    /// ボタン。
    Button,
    /// 進み具合の棒。
    Progress,
}

/// OpenThemeData に渡したクラスの名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// テーマに在る名前。
    Themed(Theme),
    /// テーマに無い名前 (測った一つ)。
    Missing,
}

/// クラスごとの、OpenThemeData を CloseThemeData より多く呼んだ数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Open {
    /// "Button"。
    buttons: u32,
    /// "Progress"。
    bars: u32,
}

/// 名前 `units` のクラス。
///
/// # 契約
/// - 拒む: 測った三つの他の名前は `None`
/// - 後: "Button" はボタン、"Progress" は進み具合の棒、"SakeNone" は無いクラス @test(sake::wizard themebtn_matches_japanese_windows) @kani(uxtheme_known_classes)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(&[u16]) -> Option<Class>)]
fn class_of(units: &[u16]) -> Option<Class> {
    let same = |name: &[u8]| units.len() == name.len() && units.iter().zip(name).all(|(unit, byte)| *unit == u16::from(*byte));
    if same(b"Button") {
        Some(Class::Themed(Theme::Button))
    } else if same(b"Progress") {
        Some(Class::Themed(Theme::Progress))
    } else if same(b"SakeNone") {
        Some(Class::Missing)
    } else {
        None
    }
}

/// 部品 `part` の状態 `state` の絵。
///
/// # 契約
/// - 拒む: 測っていない部品と状態は `None`
/// - 後: 部品 2 は状態 1〜8 のラジオ、部品 3 は状態 1〜12 のチェック @kani(uxtheme_button_sprites) @test(sake::wizard themebtn_matches_japanese_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> Option<&Sprite>)]
fn sprite(part: u32, state: u32) -> Option<&'static Sprite> {
    let table: &'static [Sprite] = match part {
        2 => &radio::RADIO,
        3 => &check::CHECK,
        _ => return None,
    };
    table.get(usize::try_from(state.checked_sub(1)?).ok()?)
}

/// `OpenThemeData(ウィンドウ, クラスの名前の並び)`。
///
/// # 契約
/// - 拒む: 読めない名前、[`class_of`] の拒む名前、数え切れない回数は `End`
/// - 後: 在るクラスなら開いた数を一つ増やし、最後のエラーを 0 にしてハンドルを返す。無いクラスなら最後のエラーを 0x80070490 にして NULL @test(sake::wizard themebtn_matches_japanese_windows) @test(sake::wizard themebar_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 他の関数を呼んだことにした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (Hwnd, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_theme_data(ctx: &mut Ctx<'_, '_, Uxtheme>, (_hwnd, classes): (Hwnd, TextIn<Wide>)) -> Result<Reply, End> {
    let classes = classes.va();
    const API: &str = "OpenThemeData";
    let refused = || unsupported(API, UxthemeCase::UnmeasuredThemeClass);
    let name = abi::read_wide(ctx.process(), ctx.env(), classes, NAME_LIMIT).or_unsupported(API, UxthemeCase::UnmeasuredThemeClass)?.ok_or_else(refused)?;
    let class = class_of(name.units()).ok_or_else(refused)?;
    let dll = ctx.dll_mut();
    dll.other_asked = true;
    let (count, theme) = match class {
        Class::Themed(Theme::Button) => (&mut dll.buttons, BUTTON),
        Class::Themed(Theme::Progress) => (&mut dll.bars, PROGRESS),
        Class::Missing => return ctx.fail(WinError::THEME_CLASS_NOT_FOUND, 0),
    };
    *count = count.checked_add(1).ok_or_else(refused)?;
    ctx.fail(WinError::SUCCESS, theme)
}

/// `CloseThemeData(テーマ)`。
///
/// # 契約
/// - 拒む: 開いていないハンドルは `End`
/// - 後: 開いた数を一つ減らして S_OK。最後のエラーは変えない @test(sake::wizard themebtn_matches_japanese_windows) @test(sake::wizard themebar_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (Htheme,)) -> Result<Reply, End>)]
fn close_theme_data(ctx: &mut Ctx<'_, '_, Uxtheme>, (theme,): (Htheme,)) -> Result<Reply, End> {
    let theme = theme.0;
    let (_, Open { buttons, bars }) = opened(ctx, "CloseThemeData", theme)?;
    let dll = ctx.dll_mut();
    dll.other_asked = true;
    dll.buttons = buttons;
    dll.bars = bars;
    Ok(Reply::Return(S_OK))
}

/// 開いているハンドル `theme` のクラスと、閉じた後の開いた数。
///
/// # 契約
/// - 拒む: 開いていないハンドルは `End`
/// - 後: [`closed`] の答え @test(sake::wizard themebtn_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<Uxtheme>, &str, u32) -> Result<(Theme, Open), End>)]
fn opened(ctx: &Ctx<'_, '_, Uxtheme>, api: &'static str, theme: u32) -> Result<(Theme, Open), End> {
    let Uxtheme { buttons, bars, .. } = *ctx.dll();
    closed(Open { buttons, bars }, theme).ok_or(unsupported(api, UxthemeCase::ClosedTheme))
}

/// テーマを `open` の数だけ開いているときの、`theme` のクラスと、閉じた後の数。
///
/// # 契約
/// - 拒む: 渡したハンドルでないか、そのクラスを一度も開いていなければ `None` @kani(uxtheme_closed)
/// - 後: そのクラスだけが一つ少ない数 @kani(uxtheme_closed) @test(sake::wizard themebtn_matches_japanese_windows)
///
/// 篩型で絞らない: 数とハンドルはどの値でも (比べて引くだけ)
#[flux_rs::spec(fn(Open, u32) -> Option<(Theme, Open)>)]
const fn closed(open: Open, theme: u32) -> Option<(Theme, Open)> {
    match (theme, open.buttons.checked_sub(1), open.bars.checked_sub(1)) {
        (BUTTON, Some(buttons), _) => Some((Theme::Button, Open { buttons, ..open })),
        (PROGRESS, _, Some(bars)) => Some((Theme::Progress, Open { bars, ..open })),
        _ => None,
    }
}

/// テーマ `theme` の部品 `part` の状態 `state` を、描く面の矩形 `area` に描く絵。
///
/// # 契約
/// - 拒む: [`sprite`] か [`Part::numbered`] の拒む部品と状態、13 × 13 でないボタンの矩形、[`progress::ops`] の拒む矩形は `None`
/// - 後: 部品の絵 @test(sake::wizard themebtn_matches_japanese_windows) @test(sake::wizard themebar_matches_japanese_windows)
///
/// 篩型で絞らない: 番号と座標はどの値でも (表を引いて比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Theme, u32, u32, Area) -> Option<Vec<Op>>)]
fn look(theme: Theme, part: u32, state: u32, area: Area) -> Option<Vec<Op>> {
    match theme {
        Theme::Button => {
            let sprite = sprite(part, state)?;
            let square = area.left.checked_add(SIDE)? == area.right && area.top.checked_add(SIDE)? == area.bottom;
            square.then(|| vec![Op::Picture((area.left, area.top), Picture::square(sprite))])
        }
        Theme::Progress => progress::ops(Part::numbered(part, state)?, area),
    }
}

/// `DrawThemeBackground(テーマ, DC, 部品, 状態, 長方形, 切り取り)`。
///
/// # 契約
/// - 拒む: 開いていないハンドル、[`look`] の拒む部品・状態・長方形、読めない長方形、[`needs::draw`] の拒むものは `End`
/// - 後: 部品の絵を、切り取りの長方形があればその中だけに描いて S_OK。最後のエラーは変えない @test(sake::wizard themebtn_matches_japanese_windows) @test(sake::wizard themebar_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (Htheme, Hdc, EnumNumber, EnumNumber, Va, Va)) -> Result<Reply, End>)]
fn draw_theme_background(ctx: &mut Ctx<'_, '_, Uxtheme>, (theme, dc, part, state, rect, clip): (Htheme, Hdc, EnumNumber, EnumNumber, Va, Va)) -> Result<Reply, End> {
    let (theme, dc, part, state, rect, clip) = (theme.0, dc.0, part.0, state.0, rect.get(), clip.get());
    const API: &str = "DrawThemeBackground";
    let refused = || unsupported(API, UxthemeCase::UnmeasuredThemePart);
    let (theme, _) = opened(ctx, API, theme)?;
    ctx.dll_mut().other_asked = true;
    let at = ctx.at();
    let mut read = |rect: u32| read_rect_16(ctx.process(), ctx.env(), at, rect)?.map_err(|_| refused());
    let area = read(rect)?;
    let clip = if clip == 0 { None } else { Some(read(clip)?) };
    let mut ops = Vec::new();
    if let Some(clip) = clip {
        ops.push(Op::Within(needs::device(ctx, API, dc, clip)?));
    }
    let area = needs::device(ctx, API, dc, area)?;
    ops.extend(look(theme, part, state, area).ok_or_else(refused)?);
    needs::draw(ctx, API, dc, &ops)?;
    Ok(Reply::Return(S_OK))
}
