//! コントロールの絵の長さと置き場の Kani の検証。

use sake_raster::gdi::region::Area;

use super::{Reach, Slack, arrow_of, middle, nested, progress_length};

/// 進み具合の棒の長さは 0 以上 `room` - 1 以下で、そこに達しなければ正確な長さとの差は半画素以下 (空の範囲は 0)。8 ビットの範囲と幅。
#[kani::proof]
#[kani::unwind(1)]
fn user_progress_length() {
    let (room, low, high, pos): (u8, i8, i8, i8) = kani::any();
    let length = progress_length(u32::from(room), Reach { low: i32::from(low), high: i32::from(high), pos: i32::from(pos) });
    let most = i64::from(room.saturating_sub(1));
    assert!((0..=most).contains(&length));
    let whole = i64::from(high) - i64::from(low);
    if whole <= 0 {
        assert_eq!(length, 0);
    } else {
        let done = i64::from(pos.clamp(low, high)) - i64::from(low);
        let twice = 2 * (length * whole - i64::from(room) * done);
        assert!(twice <= whole && (length == most || -whole < twice));
    }
}

/// どの高さのコンボボックスでも、描く三角はボタン (幅 17、高さは 4 低い) の縁の内に収まり、21 からは上の余りが下と同じか 1 広い。
#[kani::proof]
#[kani::unwind(1)]
fn user_combo_arrow() {
    let height: u32 = kani::any();
    let Some(arrow) = arrow_of(height) else {
        assert!(height < 21);
        return;
    };
    let button = i64::from(height) - 4;
    let (left, top) = arrow.at;
    let (right, below) = (17 - left - (arrow.rows * 2 - 1), button - top - arrow.rows);
    assert!(left >= 2 && top >= 2 && right >= 2 && below >= 2);
    if height >= 21 {
        assert!(top - below == 0 || top - below == 1);
    }
}

/// 四辺を内へ同じだけ動かした矩形。幅と高さは 2 倍だけ縮む。
#[kani::proof]
#[kani::unwind(5)]
fn user_look_nested() {
    let at: [i32; 4] = kani::any();
    let by: u16 = kani::any();
    let [left, top, right, bottom] = at.map(i64::from);
    let by = i64::from(by);
    let inner = nested(Area { left, top, right, bottom }, by);
    assert_eq!((inner.left - left, inner.top - top), (by, by));
    assert_eq!((inner.right - inner.left, inner.bottom - inner.top), (right - left - 2 * by, bottom - top - 2 * by));
}

/// 真ん中に置いた箱の、両側の余りの差は 1 以下。
#[kani::proof]
#[kani::unwind(1)]
fn user_control_face() {
    let (room, size): (i32, i32) = (kani::any(), kani::any());
    let (room, size) = (i64::from(room), i64::from(size));
    let before = middle(Slack { room, size });
    let after = room - size - before;
    assert!((after - before).abs() <= 1);
    assert!(room < size || before >= 0);
}
