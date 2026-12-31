//! 機械に無い書体の代わりの面の規則の証明。

use super::{StandIn, stand_in};

/// 任意の lfPitchAndFamily で、等幅か幅を決めない FF_MODERN は ＭＳ ゴシック、他の測った形は
/// ＭＳ Ｐゴシック で、FF_ROMAN と知らない家族・知らない印は答えないこと。
#[kani::proof]
#[kani::unwind(1)]
fn gdi_font_stand_in() {
    let asked: u8 = kani::any();
    let (pitch, family) = (asked & 0x0F, asked >> 4);
    let got = stand_in(asked);
    if pitch > 2 || family == 1 || family > 5 {
        assert_eq!(got, None);
    } else if pitch == 1 || asked == 0x30 {
        assert_eq!(got, Some(StandIn::Fixed));
    } else {
        assert_eq!(got, Some(StandIn::Proportional));
    }
}
