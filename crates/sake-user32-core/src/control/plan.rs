//! ダイアログのテンプレートの項目から作るコントロールの形。

#[cfg(test)]
mod tests;

use super::kind::{self, Kind};
use super::list::List;
use super::style::{
    LBS_NOTIFY, BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_OWNERDRAW, BS_PUSHBUTTON, CBS_AUTOHSCROLL, CBS_DROPDOWN, CBS_HASSTRINGS, CBS_SORT, COMMON, EDIT_STYLES, ES_MULTILINE, PBS_SMOOTH, SBS_VERT,
    SS_BITMAP, SS_BLACKFRAME, SS_BLACKRECT, SS_CENTER, SS_CENTERIMAGE, SS_ETCHEDFRAME, SS_ETCHEDHORZ, SS_ETCHEDVERT, SS_GRAYFRAME, SS_GRAYRECT, SS_ICON, SS_LEFT, SS_LEFTNOWORDWRAP,
    SS_REALSIZEIMAGE, SS_RIGHT, SS_SUNKEN, SS_TYPEMASK, SS_WHITEFRAME, SS_WHITERECT, STATIC_FLAGS, WS_BORDER, WS_CHILD, WS_EX_CLIENTEDGE, WS_EX_STATICEDGE, WS_VSCROLL,
};
use super::{Plan, Surroundings, SystemClass};
use crate::cases::User32Case;
use crate::listbox::Standard;
use crate::progress::Bar;
use crate::scrollctl::press::Held;
use crate::selection::Selection;
use crate::styles::bar_edge;
use crate::template::{ItemClass, Styles};

/// msctls_progress32 の名前 (小文字。名前は大文字と小文字を区別しない)。
const PROGRESS_CLASS: &str = "msctls_progress32";

/// テンプレートの項目のクラス `class` が msctls_progress32 か。
///
/// # 契約
/// - 後: 名前が msctls_progress32 なら真 @test(sake::guests progcc6::the_default_host_matches_windows)
#[must_use]
pub fn progress_class(class: &ItemClass) -> bool {
    matches!(class, ItemClass::Named(name) if *name == PROGRESS_CLASS.encode_utf16().collect::<Vec<u16>>())
}

/// テンプレートの項目 (クラス `class`・様式 `style`・拡張の様式 `ex_style`・文字が空か `blank`) から作るコントロールの形。
/// `comctl32` は comctl32 を読み込んだか (msctls_progress32 のクラスがあるか)。版 6 の manifest のプロセス (`version6`) ではいつもクラスがある。
///
/// # 契約
/// - 拒む: 測っていないクラス・様式・拡張の様式、文字のある像の Static、comctl32 の無い msctls_progress32 ならその場合
/// - 後: Windows 実機 (guest/dialog.golden) の様式の変わり方と種類 @test(sake::guests dialog::the_default_host_matches_windows) @kani(user_control_plan_keeps_the_child_bits)
pub fn plan(class: &ItemClass, Styles { style, ex_style }: Styles, Surroundings { blank, comctl32, version6 }: Surroundings) -> Result<Plan, User32Case> {
    if style & WS_CHILD == 0 {
        return Err(User32Case::ControlWithoutChildStyle);
    }
    if ex_style != 0 {
        return Err(User32Case::UnmeasuredControlExtendedStyle);
    }
    // ダイアログの DS_3DLOOK: WS_BORDER を WS_EX_CLIENTEDGE に替える。
    let (style, ex_style) = if style & WS_BORDER != 0 { (style & !WS_BORDER, WS_EX_CLIENTEDGE) } else { (style, 0) };
    let body = style & 0xFFFF;
    let upper = style & 0xFFFF_0000;
    let class = match class {
        ItemClass::Named(name) => kind::named(name),
        ItemClass::Button | ItemClass::Edit | ItemClass::Static | ItemClass::ListBox | ItemClass::ScrollBar | ItemClass::ComboBox => class.clone(),
    };
    match &class {
        ItemClass::Static => {
            let image_flags = if matches!(body & SS_TYPEMASK, SS_BITMAP | SS_ICON) { SS_REALSIZEIMAGE } else { 0 };
            if body & SS_TYPEMASK == SS_ICON && body & (SS_CENTERIMAGE | SS_REALSIZEIMAGE) == SS_CENTERIMAGE | SS_REALSIZEIMAGE {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            if upper & !COMMON != 0 || body & !(SS_TYPEMASK | STATIC_FLAGS | image_flags) != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            let sunken = if body & SS_SUNKEN != 0 { WS_EX_STATICEDGE } else { 0 };
            let (kind, edge) = match body & SS_TYPEMASK {
                SS_LEFT | SS_CENTER | SS_RIGHT | SS_LEFTNOWORDWRAP => (Kind::TextStatic, sunken),
                SS_ICON => (Kind::IconStatic { icon: 0 }, sunken),
                SS_BITMAP if blank => (Kind::ImageStatic { image: 0 }, sunken),
                SS_BITMAP => return Err(User32Case::ImageStaticWithResource),
                SS_ETCHEDHORZ => (Kind::EtchedStatic { vertical: false }, WS_EX_STATICEDGE),
                SS_ETCHEDVERT => (Kind::EtchedStatic { vertical: true }, WS_EX_STATICEDGE),
                SS_ETCHEDFRAME | SS_GRAYFRAME | SS_BLACKRECT | SS_GRAYRECT | SS_WHITERECT | SS_BLACKFRAME | SS_WHITEFRAME => (Kind::FrameStatic, sunken),
                _ => return Err(User32Case::UnmeasuredControlStyle),
            };
            Ok(Plan { class: SystemClass::Static, style, ex_style: ex_style | edge, kind })
        }
        ItemClass::Button => {
            if upper & !COMMON != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            let kind = match body {
                BS_PUSHBUTTON | BS_DEFPUSHBUTTON => Kind::PushButton { default: body == BS_DEFPUSHBUTTON },
                BS_GROUPBOX => Kind::GroupBox,
                BS_OWNERDRAW => Kind::OwnerButton,
                _ => kind::check_button(body).ok_or(User32Case::UnmeasuredControlStyle)?,
            };
            Ok(Plan { class: SystemClass::Button, style, ex_style, kind })
        }
        ItemClass::Edit => {
            if upper & !COMMON != 0 || body & !EDIT_STYLES != 0 {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            Ok(Plan { class: SystemClass::Edit, style, ex_style, kind: Kind::Edit { multiline: body & ES_MULTILINE != 0, in_combo: false, selection: Selection::default() } })
        }
        ItemClass::ComboBox => {
            if upper & !(COMMON | WS_VSCROLL) != 0 || ex_style != 0 || body & !(CBS_DROPDOWN | CBS_AUTOHSCROLL | CBS_SORT) != 0 || body & 0x3 != CBS_DROPDOWN {
                return Err(User32Case::UnmeasuredControlStyle);
            }
            let style = (style & !WS_VSCROLL) | CBS_HASSTRINGS;
            Ok(Plan { class: SystemClass::ComboBox, style, ex_style, kind: Kind::ComboBox { list: Box::new(List::new(style & CBS_SORT != 0)), dropped: 0 } })
        }
        ItemClass::Named(_) if progress_class(&class) => progress(Styles { style, ex_style }, Surroundings { blank, comctl32, version6 }),
        ItemClass::ListBox => list_box(Styles { style, ex_style }),
        ItemClass::ScrollBar | ItemClass::Named(_) => scroll_bar(&class, Styles { style, ex_style }),
    }
}

/// テンプレートの ListBox の項目の形。作った一覧は WS_VSCROLL を外し、項目が溢れるまで棒を出さない。
///
/// # 契約
/// - 拒む: LBS_NOTIFY の他の一覧の様式 (所有者描画・並べる・複数選ぶなど) は `UnmeasuredControlStyle`
/// - 後: 空の一覧。行の高さは置くときに決まる @test(sake::guests listplain::the_default_host_matches_windows)
fn list_box(Styles { style, ex_style }: Styles) -> Result<Plan, User32Case> {
    if style & !(COMMON | WS_VSCROLL | LBS_NOTIFY) != 0 || style & LBS_NOTIFY == 0 {
        return Err(User32Case::UnmeasuredControlStyle);
    }
    let state = Box::new(Standard::new(0, style & WS_VSCROLL != 0));
    Ok(Plan { class: SystemClass::ListBox, style: style & !WS_VSCROLL, ex_style, kind: Kind::ListBox { state } })
}

/// 進み具合の棒の項目から作る形。
///
/// # 契約
/// - 拒む: comctl32 の無い版 6 でないプロセスなら `ProgressWithoutComctl32`、測っていない様式なら `UnmeasuredControlStyle`
/// - 後: 版 6 なら視覚スタイルの棒、他は comctl32 の棒。拡張の様式は [`bar_edge`] @test(sake::guests progcc6::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows)
fn progress(Styles { style, ex_style }: Styles, Surroundings { comctl32, version6, .. }: Surroundings) -> Result<Plan, User32Case> {
    if !comctl32 && !version6 {
        return Err(User32Case::ProgressWithoutComctl32);
    }
    if style & !(COMMON | PBS_SMOOTH) != 0 {
        return Err(User32Case::UnmeasuredControlStyle);
    }
    let kind = if version6 { Kind::ThemedProgress { bar: Box::new(Bar::NEW) } } else { Kind::Progress { low: 0, high: 100, pos: 0 } };
    Ok(Plan { class: SystemClass::Progress, style, ex_style: bar_edge(ex_style, version6), kind })
}

/// テンプレートの ScrollBar の項目、または作らないクラスの項目の形。
///
/// # 契約
/// - 拒む: ScrollBar 以外のクラスは `UnmeasuredControlClass`、SBS_HORZ と SBS_VERT の他の様式は `UnmeasuredControlStyle`
/// - 後: 縦か横の棒 @test(sake::guests scrollctl::the_default_host_matches_windows)
fn scroll_bar(class: &ItemClass, Styles { style, ex_style }: Styles) -> Result<Plan, User32Case> {
    if !matches!(class, ItemClass::ScrollBar) {
        return Err(User32Case::UnmeasuredControlClass);
    }
    if style & !(COMMON | SBS_VERT) != 0 {
        return Err(User32Case::UnmeasuredControlStyle);
    }
    Ok(Plan { class: SystemClass::ScrollBar, style, ex_style, kind: Kind::ScrollBar { vertical: style & SBS_VERT != 0, held: Box::new(Held::NEW) } })
}
