//! 帯が親へ送る知らせの語と、子の置き方と、帯の情報。

use super::{Band, Hit, Placed};
use sake_geom::{Point, Rect};

/// RBN_CHILDSIZE・RBN_HEIGHTCHANGE・RBN_AUTOBREAK。
const CHILD_SIZE: u32 = 0xFFFF_FCB9;
const HEIGHT_CHANGE: u32 = 0xFFFF_FCC1;
const AUTO_BREAK: u32 = 0xFFFF_FCAB;
/// NM_RELEASEDCAPTURE。
const RELEASED_CAPTURE: u32 = 0xFFFF_FFF0;
/// NM_NCHITTEST。
const HIT_TEST: u32 = 0xFFFF_FFF2;
/// NM_CUSTOMDRAW。
const CUSTOM_DRAW: u32 = 0xFFFF_FFF4;
/// CDDS_PREPAINT。
pub const PREPAINT: u32 = 1;
/// CDDS_PREERASE。
pub const PREERASE: u32 = 3;
/// WM_NOTIFY の NMHDR を持つ帯。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notice {
    /// hwndFrom。
    pub from: u32,
    /// idFrom。
    pub id: u32,
}

/// NM_CUSTOMDRAW が知らせる描画。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawing {
    /// dwDrawStage。
    pub stage: u32,
    /// hdc。
    pub dc: u32,
    /// rc。
    pub rect: [u32; 4],
}

/// NMCUSTOMDRAW: NMHDR、段、DC、矩形、dwItemSpec (0)、uItemState (0)、lItemlParam (0)。
///
/// # 契約
/// - 後: 12 語 @test(notices_carry_the_band_and_its_rectangles) @test(sake::guests rebarshow::the_default_host_matches_windows)
#[must_use]
pub const fn custom_draw(notice: Notice, drawing: Drawing) -> [u32; 12] {
    let [left, top, right, bottom] = drawing.rect;
    [notice.from, notice.id, CUSTOM_DRAW, drawing.stage, drawing.dc, left, top, right, bottom, 0, 0, 0]
}

/// NMHDR だけの NM_RELEASEDCAPTURE。
///
/// # 契約
/// - 後: 3 語 @test(notices_carry_the_band_and_its_rectangles)
#[must_use]
pub const fn released_capture(notice: Notice) -> [u32; 3] {
    [notice.from, notice.id, RELEASED_CAPTURE]
}

/// NMMOUSE: NMHDR、dwItemSpec、dwItemData (0)、pt、dwHitInfo。
///
/// # 契約
/// - 後: 8 語 @test(notices_carry_the_band_and_its_rectangles) @test(sake::guests rebarshow::the_default_host_matches_windows)
#[must_use]
pub const fn mouse(notice: Notice, hit: Hit, at: Point<i32>) -> [u32; 8] {
    [notice.from, notice.id, HIT_TEST, hit.item, 0, at.x.cast_unsigned(), at.y.cast_unsigned(), hit.code]
}

/// NMREBARCHILDSIZE: NMHDR、uBand、wID (0)、rcChild、rcBand。
///
/// # 契約
/// - 後: 13 語 @test(notices_carry_the_band_and_its_rectangles) @test(sake::guests rebar::the_default_host_matches_windows)
#[must_use]
pub fn child_size(notice: Notice, index: u32, placed: &Placed) -> [u32; 13] {
    let [cl, ct, cr, cb] = words(placed.child);
    let [bl, bt, br, bb] = words(placed.band);
    [notice.from, notice.id, CHILD_SIZE, index, 0, cl, ct, cr, cb, bl, bt, br, bb]
}

/// NMHDR だけの RBN_HEIGHTCHANGE。
///
/// # 契約
/// - 後: 3 語 @test(notices_carry_the_band_and_its_rectangles)
#[must_use]
pub const fn height_change(notice: Notice) -> [u32; 3] {
    [notice.from, notice.id, HEIGHT_CHANGE]
}

/// NMREBARAUTOBREAK: NMHDR、uBand、wID (0)、lParam (0)、uMsg (1)、fStyleCurrent、fAutoBreak (TRUE)。
///
/// # 契約
/// - 後: 9 語 @test(notices_carry_the_band_and_its_rectangles) @test(sake::guests rebar6::the_default_host_matches_windows)
#[must_use]
pub const fn auto_break(notice: Notice, index: u32, band: &Band) -> [u32; 9] {
    [notice.from, notice.id, AUTO_BREAK, index, 0, 0, 1, band.style, 1]
}

/// RBN_CHILDSIZE から戻った rcChild の、SetWindowPos の x・y・cx・cy。
///
/// # 契約
/// - 後: 左上と、右下との差 @test(notices_carry_the_band_and_its_rectangles)
#[must_use]
pub const fn placing(child: Rect<u32>) -> [u32; 4] {
    let Rect { left, top, right, bottom } = child;
    [left, top, right.wrapping_sub(left), bottom.wrapping_sub(top)]
}

/// RB_GETBANDINFOW が番地 `at` の REBARBANDINFOW に書く欄の (番地、値)。
///
/// # 契約
/// - 後: fStyle、hwndChild、cxMinChild、cyMinChild、cx、cxHeader @test(sake::guests rebar::the_default_host_matches_windows) @test(notices_carry_the_band_and_its_rectangles)
#[must_use]
pub const fn information(band: &Band, at: u32) -> [(u32, u32); 6] {
    [
        (at.wrapping_add(8), band.style),
        (at.wrapping_add(0x20), band.child),
        (at.wrapping_add(0x24), band.width.cast_unsigned()),
        (at.wrapping_add(0x28), band.height.cast_unsigned()),
        (at.wrapping_add(0x2C), band.wanted.cast_unsigned()),
        (at.wrapping_add(0x4C), 0),
    ]
}

/// 長方形の 4 語。
fn words(rect: Rect<i32>) -> [u32; 4] {
    [rect.left, rect.top, rect.right, rect.bottom].map(i32::cast_unsigned)
}
