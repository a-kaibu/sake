//! 重なる輪郭の内と外を決める塗り方。

use sake_save::Save;

/// 閉じた輪郭の、どこを内とするか。
///
/// GDI と Direct2D は「向きの和か」、GDI+ は「偶奇か」と、逆の真偽値で持っていた。真偽値で渡すと、逆でもコンパイルが通る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum FillRule {
    /// 左から見て、辺を奇数回越えた所 (ALTERNATE、EvenOdd)。
    Alternate,
    /// 左から見て、越えた辺の向きの和が 0 でない所 (WINDING)。
    Winding,
}

/// 左から辺を越えて来た所の深さ。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Depth(i32);

impl Depth {
    /// どの辺も越えていない所。
    pub const OUTSIDE: Self = Self(0);

    /// 内か。
    ///
    /// # 契約
    /// - 後: [`FillRule::crossed`] の内 @test(a_depth_is_inside_by_its_rule)
    #[must_use]
    pub const fn is_inside(self) -> bool {
        self.0 != 0
    }
}

impl FillRule {
    /// 塗り方の全て。
    pub const EACH: [Self; 2] = [Self::Alternate, Self::Winding];

    /// 0 が偶奇、1 が向きの和の番号 (Direct2D の D2D1_FILL_MODE、GDI+ の FillMode、X11 の fill-rule) の塗り方。
    ///
    /// # 契約
    /// - 拒む: 他の番号なら `None` @test(fill_rules_have_two_numbers)
    /// - 後: 0 なら偶奇、1 なら向きの和 @test(fill_rules_have_two_numbers)
    #[must_use]
    pub const fn numbered(mode: u32) -> Option<Self> {
        match mode {
            0 => Some(Self::Alternate),
            1 => Some(Self::Winding),
            _ => None,
        }
    }

    /// 深さ `depth` の所から、向き `turn` (下なら 1、上なら -1) の辺を越えた先の深さ。
    ///
    /// # 契約
    /// - 後: [`Depth::OUTSIDE`] から順に越えると、偶奇なら越えた辺が奇数のとき、向きの和なら和が 0 でないときだけ内 @test(a_depth_is_inside_by_its_rule)
    #[must_use]
    pub const fn crossed(self, Depth(depth): Depth, turn: i32) -> Depth {
        match self {
            Self::Alternate => Depth(depth ^ 1),
            Self::Winding => Depth(depth.wrapping_add(turn)),
        }
    }

    /// 左から順に並べた、辺を越える位置と向き `crossings` の間の、内の区間。
    ///
    /// # 契約
    /// - 後: 内に入った位置から、外へ出る位置まで @test(spans_cover_what_is_inside)
    pub fn spans<T: Copy>(self, crossings: impl IntoIterator<Item = (T, i32)>) -> Vec<(T, T)> {
        let mut spans = Vec::new();
        let (mut depth, mut start) = (Depth::OUTSIDE, None);
        for (at, turn) in crossings {
            depth = self.crossed(depth, turn);
            start = match start {
                None => Some(at),
                Some(from) if depth.is_inside() => Some(from),
                Some(from) => {
                    spans.push((from, at));
                    None
                }
            };
        }
        spans
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Depth, FillRule};

    fn rule() -> impl Strategy<Value = FillRule> {
        prop::sample::select(&FillRule::EACH)
    }

    proptest! {
        #[test]
        fn fill_rules_have_two_numbers(mode: u32) {
            prop_assert_eq!(FillRule::EACH.map(Some), [0, 1].map(FillRule::numbered));
            prop_assert_eq!(FillRule::numbered(mode).is_some(), mode < 2);
        }

        /// 深さは、越えた辺の数と向きの和を別に数えた内外と合う。
        #[test]
        fn a_depth_is_inside_by_its_rule(rule in rule(), turns in prop::collection::vec(prop_oneof![Just(1), Just(-1)], 0..12)) {
            let depth = turns.iter().fold(Depth::OUTSIDE, |depth, turn| rule.crossed(depth, *turn));
            let inside = match rule {
                FillRule::Alternate => turns.len() % 2 != 0,
                FillRule::Winding => turns.iter().sum::<i32>() != 0,
            };
            prop_assert_eq!(depth.is_inside(), inside);
        }

        /// 区間は、位置ごとに左の辺を数えて決めた内と合う。
        #[test]
        fn spans_cover_what_is_inside(rule in rule(), pairs in prop::collection::vec((0..30_i32, 0..30_i32, prop_oneof![Just(1), Just(-1)]), 0..6)) {
            let mut crossings: Vec<(i32, i32)> = pairs.iter().flat_map(|(from, to, turn): &(i32, i32, i32)| [(*from, *turn), (*to, turn.wrapping_neg())]).collect();
            crossings.sort_unstable();
            let spans = rule.spans(crossings.iter().copied());
            for at in 0..30 {
                let depth = crossings.iter().filter(|(x, _)| *x <= at).fold(Depth::OUTSIDE, |depth, (_, turn)| rule.crossed(depth, *turn));
                prop_assert_eq!(spans.iter().any(|(from, to)| (*from..*to).contains(&at)), depth.is_inside());
            }
        }
    }
}
