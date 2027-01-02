//! 親が描くボタン (BS_OWNERDRAW) の DRAWITEMSTRUCT の中身。

/// ODS_SELECTED (押した形)。
const ODS_SELECTED: u32 = 0x0001;
/// ODS_DISABLED。
const ODS_DISABLED: u32 = 0x0004;
/// ODS_FOCUS。
const ODS_FOCUS: u32 = 0x0010;
/// ODT_BUTTON。
const ODT_BUTTON: u32 = 4;

/// 描くボタンの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Face {
    /// 押した形か。
    pub pressed: bool,
    /// 使えないか。
    pub disabled: bool,
    /// フォーカスがあるか。
    pub focused: bool,
}

/// WM_DRAWITEM で親に知らせるボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// コントロールの番号。
    pub id: u32,
    /// ODA_*。
    pub action: u32,
    /// 形。
    pub face: Face,
    /// ボタンのハンドル。
    pub window: u32,
    /// 描く DC のハンドル。
    pub dc: u32,
    /// クライアントの大きさ (幅, 高さ)。
    pub size: sake_geom::Size<u32>,
}

/// 形 `face` の ODS_*。
///
/// # 契約
/// - 後: 押した形は ODS_SELECTED、使えないなら ODS_DISABLED、フォーカスがあれば ODS_FOCUS の和 @test(owner::tests::states)
#[must_use]
pub const fn item_state(face: Face) -> u32 {
    let selected = if face.pressed { ODS_SELECTED } else { 0 };
    let disabled = if face.disabled { ODS_DISABLED } else { 0 };
    let focus = if face.focused { ODS_FOCUS } else { 0 };
    selected | disabled | focus
}

/// ボタン `item` の DRAWITEMSTRUCT の 12 個の 32 ビットの欄。
///
/// # 契約
/// - 後: 種類は ODT_BUTTON、itemID と itemData は 0、長方形は原点からクライアントの大きさ @test(owner::tests::words)
#[must_use]
pub const fn item_words(item: Item) -> [u32; 12] {
    let Item { id, action, face, window, dc, size: sake_geom::Size { width, height } } = item;
    [ODT_BUTTON, id, 0, action, item_state(face), window, dc, 0, 0, width, height, 0]
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use super::*;

    proptest! {
        #[test]
        fn states(pressed: bool, disabled: bool, focused: bool) {
            let state = item_state(Face { pressed, disabled, focused });
            prop_assert_eq!(state & ODS_SELECTED != 0, pressed);
            prop_assert_eq!(state & ODS_DISABLED != 0, disabled);
            prop_assert_eq!(state & ODS_FOCUS != 0, focused);
            prop_assert_eq!(state & !(ODS_SELECTED | ODS_DISABLED | ODS_FOCUS), 0);
        }

        #[test]
        fn words(id: u32, action: u32, window: u32, dc: u32, width: u32, height: u32, pressed: bool) {
            let face = Face { pressed, disabled: false, focused: false };
            let words = item_words(Item { id, action, face, window, dc, size: sake_geom::Size { width, height } });
            prop_assert_eq!(words, [ODT_BUTTON, id, 0, action, item_state(face), window, dc, 0, 0, width, height, 0]);
        }
    }
}
