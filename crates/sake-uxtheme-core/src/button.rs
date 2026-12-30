//! 視覚スタイルのボタンの部品の絵 (uxtheme の `OpenThemeData`・`CloseThemeData`・`DrawThemeBackground`)。
//!
//! 日本語版 Windows 実機 (808、guest/themebtn.ja-golden、Common-Controls 6 の manifest のあるプロセス) で測った規則:
//! - OpenThemeData (ウィンドウ、"Button") は 0 でないハンドルを返して最後のエラーを 0 にする。閉じる前にもう一度開けば同じハンドル。
//!   テーマに無いクラスは NULL で、最後のエラーは HRESULT の 0x80070490 (ERROR_NOT_FOUND)。
//! - CloseThemeData と DrawThemeBackground は S_OK で、最後のエラーを変えない。
//! - 部品 2 (ラジオ) の状態 1〜8 と部品 3 (チェック) の状態 1〜12 は、13 × 13 の長方形に、地に重ねる絵 ([`radio`]・[`check`]) を描く。
//!   切り取りの長方形があればその中だけ、NULL なら全て。

use sake_gdi32_core::progress::{Numbered, Part};
use sake_gdi32_core::sprite::Sprite;
use sake_raster::gdi::region::Area;
use sake_save::Save;
use sake_winapi::args::{EnumNumber, Hdc, Htheme, Hwnd, TextIn, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step, refuse_fault};

use crate::cases::UxthemeCase;
use crate::themes::Themes;

mod check;
mod radio;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Open {
    /// "Button"。
    buttons: u32,
    /// "Progress"。
    bars: u32,
}

/// 部品の描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawing {
    /// ボタンの絵。
    Button(&'static Sprite),
    /// 進み具合の棒の部品。
    Progress(Part),
}

/// ボタンの絵を描ける長方形か (13 × 13 だけを測った)。
#[must_use]
pub fn square(area: Area) -> bool {
    area.left.checked_add(SIDE) == Some(area.right) && area.top.checked_add(SIDE) == Some(area.bottom)
}

/// 名前 `units` のクラス。
///
/// # 契約
/// - 拒む: 測った三つの他の名前は `None`
/// - 後: "Button" はボタン、"Progress" は進み具合の棒、"SakeNone" は無いクラス @test(sake::guests japan::themebtn::the_japanese_host_matches_windows) @kani(uxtheme_known_classes)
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
/// - 後: 部品 2 は状態 1〜8 のラジオ、部品 3 は状態 1〜12 のチェック @kani(uxtheme_button_sprites) @test(sake::guests japan::themebtn::the_japanese_host_matches_windows)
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

/// テーマを `open` の数だけ開いているときの、`theme` のクラスと、閉じた後の数。
///
/// # 契約
/// - 拒む: 渡したハンドルでないか、そのクラスを一度も開いていなければ `None` @kani(uxtheme_closed)
/// - 後: そのクラスだけが一つ少ない数 @kani(uxtheme_closed) @test(sake::guests japan::themebtn::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(Open, u32) -> Option<(Theme, Open)>)]
const fn closed(open: Open, theme: u32) -> Option<(Theme, Open)> {
    match (theme, open.buttons.checked_sub(1), open.bars.checked_sub(1)) {
        (BUTTON, Some(buttons), _) => Some((Theme::Button, Open { buttons, ..open })),
        (PROGRESS, _, Some(bars)) => Some((Theme::Progress, Open { bars, ..open })),
        _ => None,
    }
}

/// 開いているハンドル `theme` のクラスと、閉じた後の開いた数。
fn opened(open: Open, theme: u32) -> Result<(Theme, Open), Halt> {
    closed(open, theme).ok_or(Halt::Refused(UxthemeCase::ClosedTheme.into()))
}

/// 視覚スタイルの部品の関数の借りるもの。
pub struct Buttons<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// テーマの問いの状態。
    pub themes: &'a mut Themes,
    /// 開いた数。
    pub open: &'a mut Open,
}

/// `OpenThemeData(ウィンドウ, クラスの名前の並び)`。
///
/// # Errors
///
/// 読めない名前、測っていないクラス、数え切れない回数は扱わない。
pub fn open_theme_data(mut view: Buttons<'_>, (_hwnd, classes): (Hwnd, TextIn<Wide>)) -> Result<Answer, Halt> {
    let refused = || Halt::Refused(UxthemeCase::UnmeasuredThemeClass.into());
    let name = refuse_fault(view.guest.wide_string(classes.va(), NAME_LIMIT), UxthemeCase::UnmeasuredThemeClass)?.ok_or_else(refused)?;
    let class = class_of(&name).ok_or_else(refused)?;
    view.themes.called();
    let (count, theme) = match class {
        Class::Themed(Theme::Button) => (&mut view.open.buttons, BUTTON),
        Class::Themed(Theme::Progress) => (&mut view.open.bars, PROGRESS),
        Class::Missing => return Ok(Answer::fail(WinError::THEME_CLASS_NOT_FOUND, 0)),
    };
    *count = count.checked_add(1).ok_or_else(refused)?;
    Ok(Answer::fail(WinError::SUCCESS, theme))
}

/// `CloseThemeData(テーマ)`。
///
/// # Errors
///
/// 開いていないハンドルは扱わない。
pub fn close_theme_data(view: Buttons<'_>, (theme,): (Htheme,)) -> Result<Answer, Halt> {
    let (_, left) = opened(*view.open, theme.0)?;
    view.themes.called();
    *view.open = left;
    Ok(Answer::new(S_OK))
}

/// 部品の絵を DC に描く頼み。長方形は論理座標の左・上・右・下。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Draw {
    /// 描く DC。
    pub dc: u32,
    /// 描き方。
    pub drawing: Drawing,
    /// 描く長方形。
    pub rect: [i32; 4],
    /// 切り取りの長方形。
    pub clip: Option<[i32; 4]>,
}

impl Ask for Draw {
    /// 描けたら真。長方形の大きさが測ったものでなければ偽。
    type Reply = bool;
}

/// 読んだ長方形 (左・上・右・下)。読めなければ扱わない使い方。
fn rect_at(guest: &mut Guest<'_>, at: Va) -> Result<[i32; 4], Halt> {
    let bytes = refuse_fault(guest.read::<16>(at), UxthemeCase::UnmeasuredThemePart)?;
    let mut words = [0; 4];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *word = i32::from_le_bytes(*chunk);
    }
    Ok(words)
}

/// `DrawThemeBackground(テーマ, DC, 部品, 状態, 長方形, 切り取り)`。
pub struct DrawBackground;

impl Operation for DrawBackground {
    type Args = (Htheme, Hdc, EnumNumber, EnumNumber, Va, Va);
    type State<'a> = Buttons<'a>;
    type Ask = Draw;
    type Next = ();

    fn start(mut view: Buttons<'_>, (theme, dc, part, state, rect, clip): Self::Args) -> Result<Step<Draw, ()>, Halt> {
        let refused = || Halt::Refused(UxthemeCase::UnmeasuredThemePart.into());
        let (theme, _) = opened(*view.open, theme.0)?;
        view.themes.called();
        let rect = rect_at(&mut view.guest, rect)?;
        let clip = if clip.get() == 0 { None } else { Some(rect_at(&mut view.guest, clip)?) };
        let drawing = match theme {
            Theme::Button => Drawing::Button(sprite(part.0, state.0).ok_or_else(refused)?),
            Theme::Progress => Drawing::Progress(Part::numbered(Numbered { part: part.0, state: state.0 }).ok_or_else(refused)?),
        };
        Ok(Step::Ask(Draw { dc: dc.0, drawing, rect, clip }, ()))
    }

    fn resume(_: Buttons<'_>, (): (), drawn: bool) -> Result<Step<Draw, ()>, Halt> {
        if drawn { Ok(Step::Done(Answer::new(S_OK))) } else { Err(Halt::Refused(UxthemeCase::UnmeasuredThemePart.into())) }
    }
}
