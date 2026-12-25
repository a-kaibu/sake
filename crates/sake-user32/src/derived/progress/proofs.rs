//! 進み具合の棒の状態の動き方の Kani の検証。

use super::{Bar, Redraw, answer, grown, packed, share, unpacked};

/// 任意の棒 (範囲は空でなく、位置と見せている位置と伸び始めの位置は範囲の中で、見せている位置と伸び始めは位置を超えない)。
fn any() -> Bar {
    let bar = Bar { low: kani::any(), high: kani::any(), pos: kani::any(), shown: kani::any(), growth: kani::any(), light: kani::any(), moving: kani::any(), resting: kani::any(), painted: kani::any(), font: kani::any() };
    kani::assume(bar.low < bar.high && inside(bar));
    bar
}

fn inside(bar: Bar) -> bool {
    (bar.low..=bar.high).contains(&bar.pos) && (bar.low..=bar.pos).contains(&bar.shown) && bar.growth.is_none_or(|(from, _)| (bar.low..=bar.pos).contains(&from))
}

/// 任意の位置: 範囲に収まり、増えたときだけ今の見せ方から伸び始める。替わらなければ何も変えない。
#[kani::proof]
#[kani::unwind(1)]
fn user_bar_positions() {
    let (bar, pos, now): (Bar, i32, u32) = (any(), kani::any(), kani::any());
    let (after, redraw) = bar.moved(pos, now);
    assert!(inside(after) && after.pos == pos.clamp(bar.low, bar.high) && after.light == bar.light && after.font == bar.font);
    if after.pos == bar.pos {
        assert!(after == bar && redraw == Redraw::Now);
    } else if after.pos > bar.pos {
        assert!(after.growth == Some((after.shown, now)) && after.moving);
        assert!(bar.growth.is_some() || after.shown == bar.shown);
        assert_eq!(redraw, if bar.light.is_some() || bar.growth.is_some() { Redraw::Later } else { Redraw::Keep });
    } else {
        assert!(after.shown == after.pos && after.growth.is_none() && after.moving == bar.moving);
        assert_eq!(redraw, if bar.light.is_some() { Redraw::Later } else { Redraw::Now });
    }
    assert!(after.pos == bar.pos || after.resting == (bar.resting || bar.light.is_none() && after.pos != bar.high));
}

/// 新しい範囲: 止まっている棒だけが、位置と見せている位置を収めて描き直す。
#[kani::proof]
#[kani::unwind(1)]
fn user_bar_new_ranges() {
    let (bar, low, high, visible): (Bar, i32, i32, bool) = (any(), kani::any(), kani::any(), kani::any());
    let same = low == bar.low && high == bar.high;
    match bar.ranged(low, high, visible) {
        None => assert!(low >= high || low > bar.pos || low > bar.shown || bar.growth.is_some() || bar.light.is_some() || visible && same),
        Some((after, redraw)) => {
            assert!(low < high && low <= bar.pos && low <= bar.shown && !(visible && same) && bar.light.is_none() && bar.growth.is_none() && redraw == Redraw::Now);
            assert_eq!(after, Bar { low, high, pos: bar.pos.clamp(low, high), shown: bar.shown.clamp(low, high), ..bar });
        }
    }
}

/// 動かすタイマー: 伸び終われば位置を見せ、伸びても光っても居なければタイマーを外す。
#[kani::proof]
#[kani::unwind(1)]
fn user_bar_ticks() {
    let mut bar = any();
    let begun: u32 = kani::any();
    let now: u32 = kani::any();
    // 伸びの途中の位置は `user_bar_growth` が確かめる。ここでは伸びていないか、伸び終わったもの。
    let grows: bool = kani::any();
    bar.growth = if grows { Some((bar.shown, begun)) } else { None };
    kani::assume(!grows || now.wrapping_sub(begun) >= 500);
    let (after, redraw) = bar.ticked(now);
    assert!(after.growth.is_none() && after.moving == bar.light.is_some() && after.light == bar.light);
    if grows {
        assert!(after.shown == bar.pos && after.resting == (bar.resting && bar.pos != bar.high));
        assert_eq!(redraw, if bar.painted.is_some_and(|painted| now.wrapping_sub(painted) > 150) { Redraw::Now } else { Redraw::Later });
    } else {
        assert!(after.shown == bar.shown && after.resting == bar.resting);
        assert_eq!(redraw, if bar.light.is_some() { Redraw::Later } else { Redraw::Keep });
    }
}

/// 休みのタイマー: 流れていなくていっぱいでない棒だけが、左の外から光り始める。
#[kani::proof]
#[kani::unwind(1)]
fn user_bar_rests() {
    let bar = any();
    let after = bar.rested();
    let starts = bar.light.is_none() && bar.pos != bar.high;
    assert_eq!(after, Bar { resting: false, light: if starts { Some(-127) } else { bar.light }, moving: starts || bar.moving, ..bar });
}

/// 光は描くごとに 12 進み、塗りの右の端を過ぎれば消える。
#[kani::proof]
#[kani::unwind(1)]
fn user_bar_lights() {
    let bar = any();
    let right: i32 = kani::any();
    kani::assume(bar.light.is_none_or(|light| light <= 0x7FFF));
    let (after, drawn) = bar.drawn(right);
    match bar.light.map(|light| light + 12) {
        None => assert!(after == bar && drawn.is_none()),
        Some(light) if light < right => assert!(drawn == Some(light) && after == Bar { light: drawn, ..bar }),
        Some(_) => assert!(drawn.is_none() && after == Bar { light: None, resting: bar.resting || bar.pos != bar.high, ..bar }),
    }
}

/// 幅 511 画素 (実機で測った棒は 487) までの塗りの上の光: 両端で 0、真ん中で最も濃く、左右の濃さの差は高々 1。
#[kani::proof]
#[kani::unwind(1)]
fn user_bar_shares() {
    let (right, gone): (u16, u16) = (kani::any(), kani::any());
    kani::assume(right < 512);
    let (right, gone) = (i32::from(right), i32::from(gone));
    let whole = right + 127;
    kani::assume(gone <= whole);
    let got = share(gone - 127, right);
    assert!(got.abs_diff(share(whole - gone - 127, right)) <= 1);
    assert!(gone != 0 && gone != whole || got == 0);
    assert!(gone * 2 != whole || got == 255);
}

/// 16 ビットの範囲の中の伸び方: 始めと終わりの間で、500 ミリ秒で終わる。
#[kani::proof]
#[kani::unwind(1)]
fn user_bar_growth() {
    let (from, to, elapsed): (u16, u16, u32) = (kani::any(), kani::any(), kani::any());
    kani::assume(from <= to);
    let shown = grown(i32::from(from), i32::from(to), elapsed);
    assert_eq!(shown.is_none(), elapsed >= 500);
    assert!(shown.is_none_or(|shown| i32::from(from) <= shown && shown <= i32::from(to)));
}

/// 範囲の語は、分けて詰めれば戻る。
#[kani::proof]
#[kani::unwind(1)]
fn user_bar_ranges() {
    let word: u32 = kani::any();
    let (low, high) = unpacked(word);
    assert!(low == (word & 0xFFFF).cast_signed() && high == (word >> 16).cast_signed());
    assert_eq!(packed(low, high), Some(word));
}

#[kani::proof]
#[kani::unwind(1)]
fn user_bar_answers() {
    let (message, wparam): (u32, u32) = (kani::any(), kani::any());
    if let Some(value) = answer(message, wparam) {
        assert!(message != 0x0410 || wparam != 2 && wparam != 3);
        assert_eq!(value, u32::from(message == 0x0411 || message == 0x0014 || message == 0x0410 && wparam == 1));
    }
}
