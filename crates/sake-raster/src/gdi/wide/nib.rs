//! 太い線の端と継ぎ目と、ペン先の形。

use super::*;

/// ペンの先の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
    /// 丸い先。
    Round,
    /// 四角く突き出た先。
    Square,
    /// 端で切りそろえた先。
    Flat,
}

/// 折れ目の形。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Join {
    /// 丸い折れ目。
    Round,
    /// 斜めに切った折れ目。
    Bevel,
    /// 側線を延ばして交わらせる折れ目。延ばす長さが、太さの半分にこの限り (SetMiterLimit) を掛けたものを越えれば斜めに切る。
    Miter(f32),
}

/// 太いペン。
#[derive(Clone, Debug, PartialEq)]
pub struct Nib {
    /// 先の輪。
    pub(super) ring: Ring,
    /// 太さ。画素の数。
    pub(super) width: u32,
    /// 端の形。
    pub(super) cap: Cap,
    /// 折れ目の形。
    pub(super) join: Join,
    /// 破線の種類。実線なら `None`。
    pub(super) broken: Option<Broken>,
}

impl Nib {
    /// 太さ `width` 画素 (0 は 1 と同じ) のペン。
    #[must_use]
    pub fn new(width: u32, cap: Cap, join: Join) -> Nib {
        let width = width.max(1);
        Nib { ring: Ring::new(width), width, cap, join, broken: None }
    }

    /// 横と縦の直径が `diameter` の、端も継ぎも丸い実線のペン。伸縮する写像の下の太いペン (guest/scalepen.golden)。
    #[must_use]
    pub fn oval(diameter: Diameter) -> Nib {
        let width = diameter.across.saturating_add(8).checked_div(16).absent(Absent::DividedByZero, 1).max(1);
        Nib { ring: Ring::oval(diameter), width, cap: Cap::Round, join: Join::Round, broken: None }
    }

    /// 継ぎを尖らせた (限り `limit`) ペン。
    #[must_use]
    pub fn mitered(self, limit: f32) -> Nib { Nib { join: Join::Miter(limit), ..self } }

    /// 破線の種類 `broken` を持つペン。
    #[must_use]
    pub fn broken(self, broken: Broken) -> Nib {
        Nib { broken: Some(broken), ..self }
    }

    /// 輪郭 `figure` をなぞった跡の輪。開いた輪郭は一つの輪、閉じた輪郭は右の側と左の側の二つの輪になる。
    ///
    /// # 契約
    /// - 後: Windows の WidenPath の輪。破線のペンは点灯の区間ごとの輪で、切れなければ [`Uncut`] @test(sake::guests widenpath::the_default_host_matches_windows)
    pub fn trace(&self, figure: &Figure) -> Result<Vec<Vec<Spot>>, Uncut> {
        let track = Track::new(figure);
        match self.broken {
            // 長さの無い輪郭は、破線でも実線の点になる。
            Some(broken) if track.len() > 1 => Ok(broken::cut(&track, &broken.cycle(self.width, self.cap))?.iter().flat_map(|dash| self.outline(&dash.track, dash.seam)).collect()),
            Some(_) | None => Ok(self.outline(&track, None)),
        }
    }

    /// 通り道 `track` をなぞった跡の輪。`seam` は開いた通り道の、閉じた輪郭の始まりだった点。
    pub(super) fn outline(&self, track: &Track, seam: Option<usize>) -> Vec<Vec<Spot>> {
        let mut trail = Trail { nib: self, spots: Vec::new() };
        let mut loops: Vec<Vec<Pt>> = if track.len() == 1 {
            trail.dot(track.stops.first().map(|stop| stop.at).absent(Absent::Empty, (0, 0)));
            vec![trail.spots]
        } else if track.round() {
            [Hand::Right, Hand::Left].map(|hand| self.side(track, hand)).into()
        } else {
            trail.along(track, seam);
            vec![trail.spots]
        };
        loops.retain(|spots| !spots.is_empty());
        loops.iter().map(|spots| narrowed(spots)).collect()
    }

    /// 閉じた通り道の片側の輪。右は二番目の点から進み、左は最初の点から戻る。
    pub(super) fn side(&self, track: &Track, hand: Hand) -> Vec<Pt> {
        let mut trail = Trail { nib: self, spots: Vec::new() };
        let onward = (1..track.len()).chain([0]);
        match hand {
            Hand::Right => onward.for_each(|index| trail.corner(track, index, hand)),
            Hand::Left => onward.rev().for_each(|index| trail.corner(track, index, hand)),
        }
        trail.spots
    }

    /// 端も折れ目も丸いか。
    pub(super) fn rounded(&self) -> bool {
        self.cap == Cap::Round && self.join == Join::Round
    }

    /// 向き `way` の側 `hand` の側線の、中心からのずれ。`drawn` ならペンの頂点から、他は平らな側線から取る。
    pub(super) fn beside(&self, way: Pt, hand: Hand, drawn: bool) -> Pt {
        if drawn {
            let spot = self.ring.spot(self.ring.drawn(way, hand));
            return (half_pixel(spot.0), half_pixel(spot.1));
        }
        match hand {
            Hand::Right => self.ring.flat(way),
            Hand::Left => opposite(self.ring.flat(way)),
        }
    }

    /// 折れ目に入る側線のずれ `a` を向き `along_a` へ延ばして、出る側線 (ずれ `b`、向き `along_b`) と交わる点。限りを越えれば `None`。
    ///
    /// 長さは、右の側で見た交点を画素へ切り捨てた所までで測る。
    pub(super) fn miter(&self, (a, along_a): (Pt, Pt), (b, along_b): (Pt, Pt), hand: Hand, limit: f32) -> Option<Pt> {
        let turned = |spot: Pt| if hand == Hand::Right { spot } else { opposite(spot) };
        let (a, b) = (turned(a), turned(b));
        let den = cross(along_a, along_b);
        if den == 0 {
            return None;
        }
        let apart = plus(b, opposite(a));
        let share = cross(apart, along_b);
        let ahead = mul(den.signum(), share);
        // 線に沿って進む長さを 1/16 画素へ丸めてから足す。真ん中は進む方へ。
        let meet = |from: i128, along: i128| {
            let step = mul(along, ahead);
            add(from, mul(step.signum(), round_ratio(step.saturating_abs(), den.saturating_abs())))
        };
        let tip = (meet(a.0, along_a.0), meet(a.1, along_a.1));
        let pixel = |v: i128| f64::from(i32::clamped(floor_div(v, 16)));
        let reach = f64::from(limit) * f64::from(self.width) / 2.0;
        (pixel(tip.0) * pixel(tip.0) + pixel(tip.1) * pixel(tip.1) <= reach * reach).then(|| turned(tip))
    }
}
