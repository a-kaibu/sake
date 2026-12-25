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

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, read_rect_16, unsupported};
use crate::win::args::{EnumNumber, Hdc, Htheme, TextIn, Wide};
use crate::win::cases::UxthemeCase;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::gdi32::sprite::Sprite;
use crate::win::user32::Hwnd;
use crate::win::uxtheme::{Uxtheme, needs};

/// 視覚スタイルの部品の関数。
pub static APIS: [Api; 3] = [
    api!(Uxtheme, "OpenThemeData", open_theme_data),
    api!(Uxtheme, "CloseThemeData", close_theme_data),
    api!(Uxtheme, "DrawThemeBackground", draw_theme_background),
];

/// "Button" のテーマのハンドル。値はどれでも (0 でないことと、開いている間は同じことだけを測った)。
const BUTTON: u32 = 0x0001_0001;
/// 測った長方形の一辺。
const SIDE: i32 = 13;
/// S_OK。
const S_OK: u32 = 0;
/// クラスの名前の長さの上限。
const NAME_LIMIT: usize = 260;

/// OpenThemeData に渡したクラスの名前。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    /// ボタン。
    Button,
    /// テーマに無い名前 (測った一つ)。
    Missing,
}

/// 名前 `units` のクラス。
///
/// # 契約
/// - 拒む: 測った二つの他の名前は `None`
/// - 後: "Button" はボタン、"SakeNone" は無いクラス @test(sake::wizard themebtn_matches_japanese_windows) @kani(uxtheme_known_classes)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(&[u16]) -> Option<Class>)]
fn class_of(units: &[u16]) -> Option<Class> {
    let same = |name: &[u8]| units.len() == name.len() && units.iter().zip(name).all(|(unit, byte)| *unit == u16::from(*byte));
    if same(b"Button") {
        Some(Class::Button)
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
/// - 後: "Button" なら開いた数を一つ増やし、最後のエラーを 0 にしてハンドルを返す。無いクラスなら最後のエラーを 0x80070490 にして NULL @test(sake::wizard themebtn_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 他の関数を呼んだことにした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (Hwnd, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_theme_data(ctx: &mut Ctx<'_, '_, Uxtheme>, (_hwnd, classes): (Hwnd, TextIn<Wide>)) -> Result<Reply, End> {
    let classes = classes.va();
    const API: &str = "OpenThemeData";
    let refused = || unsupported(API, UxthemeCase::UnmeasuredThemeClass);
    let name = abi::read_wide(ctx.core().process, ctx.env(), classes, NAME_LIMIT).or_unsupported(API, UxthemeCase::UnmeasuredThemeClass)?.ok_or_else(refused)?;
    let class = class_of(name.units()).ok_or_else(refused)?;
    let dll = ctx.dll_mut();
    dll.other_asked = true;
    match class {
        Class::Button => {
            dll.buttons = dll.buttons.checked_add(1).ok_or_else(refused)?;
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(Reply::Return(BUTTON))
        }
        Class::Missing => ctx.fail(WinError::THEME_CLASS_NOT_FOUND, 0),
    }
}

/// `CloseThemeData(テーマ)`。
///
/// # 契約
/// - 拒む: 開いていないハンドルは `End`
/// - 後: 開いた数を一つ減らして S_OK。最後のエラーは変えない @test(sake::wizard themebtn_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (Htheme,)) -> Result<Reply, End>)]
fn close_theme_data(ctx: &mut Ctx<'_, '_, Uxtheme>, (theme,): (Htheme,)) -> Result<Reply, End> {
    let theme = theme.0;
    let left = opened(ctx, "CloseThemeData", theme)?;
    let dll = ctx.dll_mut();
    dll.other_asked = true;
    dll.buttons = left;
    Ok(Reply::Return(S_OK))
}

/// 開いているハンドル `theme` を閉じた後の、開いた数。
///
/// # 契約
/// - 拒む: 開いていないハンドルは `End`
/// - 後: 今の開いた数より一つ少ない数 @test(sake::wizard themebtn_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Ctx<Uxtheme>, &str, u32) -> Result<u32, End>)]
fn opened(ctx: &Ctx<'_, '_, Uxtheme>, api: &'static str, theme: u32) -> Result<u32, End> {
    closed(ctx.dll().buttons, theme).ok_or(unsupported(api, UxthemeCase::ClosedTheme))
}

/// ボタンのテーマを `buttons` 回開いているときに `theme` を閉じた後の回数。
///
/// # 契約
/// - 拒む: ボタンのハンドルでないか、一度も開いていなければ `None` @kani(uxtheme_closed)
/// - 後: 一つ少ない数 @kani(uxtheme_closed) @test(sake::wizard themebtn_matches_japanese_windows)
///
/// 篩型で絞らない: 数とハンドルはどの値でも (比べて引くだけ)
#[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
const fn closed(buttons: u32, theme: u32) -> Option<u32> {
    if theme == BUTTON { buttons.checked_sub(1) } else { None }
}

/// `DrawThemeBackground(テーマ, DC, 部品, 状態, 長方形, 切り取り)`。
///
/// # 契約
/// - 拒む: 開いていないハンドル、[`sprite`] の拒む部品と状態、13 × 13 でない長方形、読めない長方形、[`needs::lay_sprite`] の拒むものは `End`
/// - 後: 絵を長方形に重ねて S_OK。最後のエラーは変えない @test(sake::wizard themebtn_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Uxtheme>, (Htheme, Hdc, EnumNumber, EnumNumber, Va, Va)) -> Result<Reply, End>)]
fn draw_theme_background(ctx: &mut Ctx<'_, '_, Uxtheme>, (theme, dc, part, state, rect, clip): (Htheme, Hdc, EnumNumber, EnumNumber, Va, Va)) -> Result<Reply, End> {
    let (theme, dc, part, state, rect, clip) = (theme.0, dc.0, part.0, state.0, rect.get(), clip.get());
    const API: &str = "DrawThemeBackground";
    let refused = || unsupported(API, UxthemeCase::UnmeasuredThemePart);
    opened(ctx, API, theme)?;
    ctx.dll_mut().other_asked = true;
    let sprite = sprite(part, state).ok_or_else(refused)?;
    let at = ctx.at();
    let mut read = |rect: u32| read_rect_16(ctx.core().process, ctx.env(), at, rect)?.map_err(|_| refused());
    let [left, top, right, bottom] = read(rect)?;
    if left.checked_add(SIDE) != Some(right) || top.checked_add(SIDE) != Some(bottom) {
        return Err(refused());
    }
    let clip = if clip == 0 { None } else { Some(read(clip)?) };
    needs::lay_sprite(ctx, API, dc, (left, top), clip, sprite)?;
    Ok(Reply::Return(S_OK))
}
