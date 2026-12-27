//! テーマ無しの SysTabControl32 の、マウスのボタンとキーが選びとフォーカスをどうするか (Windows 実機 guest/tabclick.golden)。
//!
//! - 左のボタンを押したとき、押した見出しが選んでいないものなら選び、選んでいるものならタブがフォーカスを取る。
//!   TCS_FOCUSONBUTTONDOWN のタブは選んでいない見出しでもフォーカスを取り、TCS_FOCUSNEVER のタブは取らない。
//! - 左右のキーは一つ隣を、Home と End は端を選ぶ。端より先は無い。選びが無いときの左右は最初の見出し。
//! - 当たり判定は見出しの長方形そのもの (選んだ見出しの広がりは含まない)。

use sake_geom::Point;

#[cfg(test)]
mod tests;

/// TCS_FOCUSONBUTTONDOWN。
const FOCUS_ON_BUTTON_DOWN: u32 = 0x1000;
/// TCS_FOCUSNEVER。
const FOCUS_NEVER: u32 = 0x8000;

/// TCHT_NOWHERE と TCHT_ONITEM。
const NOWHERE: u32 = 1;
const ON_ITEM: u32 = 6;

/// VK_END・VK_HOME・VK_LEFT・VK_RIGHT。
const END: u32 = 0x23;
const HOME: u32 = 0x24;
const LEFT: u32 = 0x25;
const RIGHT: u32 = 0x27;

/// 左のボタンを押したときにすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pressed {
    /// タブがフォーカスを取る (選ぶより先)。
    pub focus: bool,
    /// 選ぶ見出し。
    pub select: Option<u32>,
}

/// クライアントの点が乗る見出し。`items` は左・上・右・下で、右と下は含まない。
///
/// # 契約
/// - 後: 点を含む最初の見出しの位置。どれも含まなければ `None` @test(the_hit_heading_holds_the_point) @test(sake::guests tabclick::the_default_host_matches_windows)
#[must_use]
pub fn hit(items: &[[i32; 4]], Point { x, y }: Point<i32>) -> Option<u32> {
    let found = items.iter().position(|&[left, top, right, bottom]| (left..right).contains(&x) && (top..bottom).contains(&y))?;
    u32::try_from(found).ok()
}

/// 画面の点 `at` の、左上が `origin` のクライアントでの座標。
///
/// # 契約
/// - 後: `at` から `origin` を引いた点 (32 ビットの端で止まる) @test(client_points_are_relative_to_the_origin) @test(sake::guests tabclick::the_default_host_matches_windows)
#[must_use]
pub fn in_client(origin: Point<i32>, at: Point<i16>) -> Point<i32> {
    Point { x: i32::from(at.x).saturating_sub(origin.x), y: i32::from(at.y).saturating_sub(origin.y) }
}

/// TCM_HITTEST の (答え, flags)。
///
/// # 契約
/// - 後: 見出しに乗れば (位置, TCHT_ONITEM)、乗らなければ (-1, TCHT_NOWHERE) @test(a_miss_is_nowhere) @test(sake::guests tabclick::the_default_host_matches_windows)
#[must_use]
pub const fn found(hit: Option<u32>) -> (u32, u32) {
    match hit {
        Some(index) => (index, ON_ITEM),
        None => (u32::MAX, NOWHERE),
    }
}

/// 様式 `style`、選び `selected` (無ければ `None`) のタブで、左のボタンを `hit` の上で押したときにすること。
///
/// # 契約
/// - 後: 見出しの外なら何もしない。TCS_FOCUSNEVER でなければ、選んでいる見出しか TCS_FOCUSONBUTTONDOWN でフォーカスを取る。選んでいない見出しは選ぶ @test(pressing_selects_the_other_heading) @test(sake::guests tabclick::the_default_host_matches_windows)
#[must_use]
pub fn pressed(style: u32, selected: Option<u32>, hit: Option<u32>) -> Pressed {
    let Some(index) = hit else {
        return Pressed { focus: false, select: None };
    };
    let same = selected == Some(index);
    let focus = style & FOCUS_NEVER == 0 && (same || style & FOCUS_ON_BUTTON_DOWN != 0);
    Pressed { focus, select: (!same).then_some(index) }
}

/// TCN_KEYDOWN の flags: WM_KEYDOWN の lParam の上の語 (走査コードと拡張の旗)。
///
/// # 契約
/// - 後: 上の 16 ビット @test(key_flags_are_the_high_word) @test(sake::guests tabclick::the_default_host_matches_windows)
#[must_use]
pub const fn key_flags(lparam: u32) -> u32 {
    lparam >> 16
}

/// 見出しの並びと選び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Headings {
    /// 選んでいる見出し (無ければ `None`)。
    pub selected: Option<u32>,
    /// 見出しの数。
    pub count: u32,
}

/// 見出し `headings` のタブで、キー `vk` が選ぶ見出し。
///
/// # 契約
/// - 後: 左右は一つ隣 (選びが無ければ最初)、Home と End は端。今の選びと同じか、他のキーか、見出しが無ければ `None` @test(keys_stay_inside_the_headings) @test(sake::guests tabclick::the_default_host_matches_windows)
#[must_use]
pub fn keyed(vk: u32, Headings { selected, count }: Headings) -> Option<u32> {
    let last = count.checked_sub(1)?;
    let target = match vk {
        LEFT | RIGHT if selected.is_none() => 0,
        LEFT => selected?.saturating_sub(1),
        RIGHT => selected?.saturating_add(1).min(last),
        HOME => 0,
        END => last,
        _ => return None,
    };
    (selected != Some(target)).then_some(target)
}
