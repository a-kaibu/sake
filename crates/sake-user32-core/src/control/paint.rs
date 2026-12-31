//! コントロールの描き方の判断: 親へ問う色と描く部分、絵を測ってあるか。

#[cfg(test)]
mod tests;

use sake_save::Save;

use super::Kind;
use super::kind::plain_edit;
use crate::cases::User32Case;
use crate::frames::painted;
use crate::styles::WS_DISABLED;
use crate::template::Styles;

/// WM_CTLCOLORLISTBOX。
pub const WM_CTLCOLORLISTBOX: u32 = 0x0134;
/// WM_CTLCOLOREDIT。
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
/// WM_CTLCOLORBTN。
pub const WM_CTLCOLORBTN: u32 = 0x0135;
/// WM_CTLCOLORSTATIC。
pub const WM_CTLCOLORSTATIC: u32 = 0x0138;

/// 一つの WM_CTLCOLOR* の答えで描く部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Part {
    /// コントロールの全体。
    Whole,
    /// Edit の背景。
    Back,
    /// Edit の文字。
    Text,
    /// Edit の背景と文字 (選択を解いた描き直し)。
    Line,
}

/// 色の問いの番号と、問いごとに描く部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorAsk {
    /// 親へ送る WM_CTLCOLOR* の番号。
    pub message: u32,
    /// 問いごとに描く部分。
    pub parts: &'static [Part],
}

/// 一つの部分だけを描く。
const WHOLE: &[Part] = &[Part::Whole];
/// 描かない (持ち主が描くか、別の道で描く)。
const NOTHING: &[Part] = &[];
/// Edit の背景と文字。
const FIELD: &[Part] = &[Part::Back, Part::Text];

/// 種類 `kind` (様式 `styles`) のコントロールの色の問い。
///
/// # 契約
/// - 拒む: 絵を測っていない種類なら `VisibleControlRepaint`、WS_DISABLED の絵を測っていない種類なら `DisabledControlPaint`、複数行の Edit か、コンボボックスの外の [`plain_edit`] でない Edit なら `UnmeasuredControlFace`
/// - 後: ボタンは WM_CTLCOLORBTN、使える Edit と ComboBox は WM_CTLCOLOREDIT、他は WM_CTLCOLORSTATIC @test(a_color_ask_matches_the_kind) @test(sake::guests dxmenu::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
pub const fn color_ask(kind: &Kind, styles: Styles) -> Result<ColorAsk, User32Case> {
    let disabled = styles.style & WS_DISABLED != 0;
    let field = if disabled { WM_CTLCOLORSTATIC } else { WM_CTLCOLOREDIT };
    let (message, parts) = match kind {
        Kind::GroupBox | Kind::TextStatic | Kind::MessageText if disabled => return Err(User32Case::DisabledControlPaint),
        Kind::PushButton { .. } => (WM_CTLCOLORBTN, WHOLE),
        Kind::OwnerButton => (WM_CTLCOLORBTN, NOTHING),
        Kind::CheckBox { .. } | Kind::GroupBox | Kind::TextStatic | Kind::MessageText | Kind::ImageStatic { .. } | Kind::IconStatic { .. } | Kind::EtchedStatic { .. } => (WM_CTLCOLORSTATIC, WHOLE),
        Kind::ComboBox { .. } => (field, WHOLE),
        Kind::ListBox { .. } => (WM_CTLCOLORLISTBOX, WHOLE),
        Kind::Edit { in_combo, multiline, .. } => {
            if !((*in_combo && !*multiline) || plain_edit(kind, styles)) {
                return Err(User32Case::UnmeasuredControlFace);
            }
            (field, FIELD)
        }
        Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } => (WM_CTLCOLORSTATIC, NOTHING),
        Kind::FrameStatic if painted(styles.style).is_some() => (WM_CTLCOLORSTATIC, WHOLE),
        Kind::FrameStatic | Kind::ScrollBar { .. } => return Err(User32Case::VisibleControlRepaint),
    };
    Ok(ColorAsk { message, parts })
}

/// 描く時のコントロールの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// フォーカスがあるか。
    pub focused: bool,
    /// 文字の UTF-16 の単位の数。
    pub units: usize,
}

/// 種類 `kind` (様式 `styles`) のコントロールの、状態 `seen` の絵を Windows 実機で測ってあるか。
///
/// # 契約
/// - 後: フォーカスの無いコンボボックス、外の一行の Edit (使えないものはフォーカスの無いものだけ)、コンボボックスの中の Edit の空の選択 (使えるかフォーカスが無い) か
///   使えてフォーカスのある全体の選択、像のある像の Static、ボタン・組の枠・文字とアイコンと刻んだ線の Static、矩形と枠の Static だけが真 @test(a_measured_picture_matches_the_kind) @test(sake::guests editline::the_default_host_matches_windows) @test(sake::guests ctlpaint::the_default_host_matches_windows)
#[must_use]
pub fn measured(kind: &Kind, styles: Styles, Seen { focused, units }: Seen) -> bool {
    let enabled = styles.style & WS_DISABLED == 0;
    match kind {
        Kind::ComboBox { .. } => !focused,
        // 外の一行の Edit は、どの選択も測った (Windows 実機 guest/editline.golden)。使えない Edit はフォーカスの無いものだけ。
        Kind::Edit { .. } if plain_edit(kind, styles) => enabled || !focused,
        // コンボボックスの中の選択は、フォーカスのある、使える Edit の全体を選んだものだけを測った。
        Kind::Edit { selection, .. } => match selection.ends() {
            (0, 0) => enabled || !focused,
            (from, to) => enabled && focused && (from == to || (from == 0 && u32::try_from(units) == Ok(to))),
        },
        Kind::ImageStatic { image } => *image != 0,
        Kind::PushButton { .. } | Kind::CheckBox { .. } | Kind::GroupBox | Kind::TextStatic | Kind::MessageText | Kind::EtchedStatic { .. } | Kind::IconStatic { .. } | Kind::ListBox { .. } => true,
        Kind::FrameStatic => painted(styles.style).is_some(),
        Kind::OwnerButton | Kind::Progress { .. } | Kind::ThemedProgress { .. } | Kind::RichEdit { .. } | Kind::ScrollBar { .. } => false,
    }
}
