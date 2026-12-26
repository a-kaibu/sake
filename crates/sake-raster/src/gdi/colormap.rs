//! 色表の逆引きの表 (5-5-5 の 32768 ますから番号) を、Windows の作り方のとおりに作る。
//!
//! Windows は Thomas の漸増の逆引きの表の作り方を移したものを使うが、緑と青の走査の範囲を持ち越す変数が
//! 常に 0 のままなので、色表の色から離れたますは書かれないことがある。書かれないますの番号は、表を置く
//! メモリに前から入っていた値になる (guest/dibnear.golden)。ここではそのますを `None` にする。
//! 規則は Windows の win32kfull の手順を読んで (クリーンルーム)、guest/gradpal.golden で確かめている。

use crate::color::Rgb;
use sake_num::Clamped;

/// ますの数。
const CELLS: usize = 32 * 32 * 32;
/// ますの一辺。
const SIDE: i64 = 8;
/// 隣のますとの距離の増え方の増分 (2 × 辺の 2 乗)。走査の位置と距離は表の大きさと色の距離の中なので、足し引きは溢れない。
const GROWTH: i64 = 128;

/// 作った逆引きの表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colormap {
    cells: Vec<Option<u8>>,
}

/// 赤の走査の位置。緑の走査の起点が動くと、赤の走査の位置も動く。
#[derive(Clone, Copy, Default)]
struct Walk {
    /// 走査の起点の距離と、そのます。
    rdist: i64,
    gptr: i64,
    /// 緑の走査の位置の距離と、そのます。青の走査の起点が動くと、これも動く。
    gdist: i64,
    bptr: i64,
    /// 緑と青の走査の起点の座標と、そこからの距離の増分。
    ghere: i64,
    ginc: i64,
    bhere: i64,
    binc: i64,
}

/// 色表の一つの色を入れる間の状態。
struct Filling<'a> {
    dist: &'a mut [u32],
    cells: &'a mut [Option<u8>],
    index: u8,
    /// 色のます (緑と青) と、そこからの距離の増分の始め。
    home: [i64; 2],
    first: [i64; 2],
    walk: Walk,
}

impl Filling<'_> {
    /// ます `at` の今の距離が `distance` より大きいか。表の外のますは偽。
    fn farther(&self, at: i64, distance: i64) -> bool {
        usize::try_from(at).ok().and_then(|at| self.dist.get(at)).is_some_and(|&old| i64::from(old) > distance)
    }

    /// ます `at` に、距離 `distance` でこの色を書く。
    fn put(&mut self, at: i64, distance: i64) {
        let Ok(at) = usize::try_from(at) else { return };
        if let (Some(dist), Some(cell)) = (self.dist.get_mut(at), self.cells.get_mut(at)) {
            *dist = u32::clamped(distance);
            *cell = Some(self.index);
        }
    }

    /// 青の向きの走査。`restart` のときだけ全ての範囲を走り、他は範囲が 0 から 0。一つでも書けば真。
    fn blue(&mut self, restart: bool) -> bool {
        let (low, mut high) = (0, if restart { 31 } else { 0 });
        if restart {
            self.walk.bhere = self.home[1];
            self.walk.binc = self.first[1];
        }
        let mut found = false;
        let here = self.walk.bhere;
        let (mut b, mut d, mut step, mut at) = (here, self.walk.gdist, self.walk.binc, self.walk.bptr);
        while b <= high && !self.farther(at, d) {
            b = b.wrapping_add(1);
            at = at.wrapping_add(1);
            d = d.wrapping_add(step);
            step = step.wrapping_add(GROWTH);
        }
        if b <= high {
            if b > here {
                self.walk.bhere = b;
                self.walk.bptr = at;
                self.walk.gdist = d;
                self.walk.binc = step;
            }
            found = true;
            while b <= high && self.farther(at, d) {
                self.put(at, d);
                b = b.wrapping_add(1);
                at = at.wrapping_add(1);
                d = d.wrapping_add(step);
                step = step.wrapping_add(GROWTH);
            }
        }
        high = self.walk.bhere.wrapping_sub(1);
        let mut step = self.walk.binc.wrapping_sub(GROWTH);
        let (mut b, mut d, mut at) = (high, self.walk.gdist.wrapping_sub(step), self.walk.bptr.wrapping_sub(1));
        if !found {
            while b >= low {
                if self.farther(at, d) {
                    self.walk.bhere = b;
                    self.walk.bptr = at;
                    self.walk.gdist = d;
                    self.walk.binc = step;
                    found = true;
                    break;
                }
                b = b.wrapping_sub(1);
                at = at.wrapping_sub(1);
                step = step.wrapping_sub(GROWTH);
                d = d.wrapping_sub(step);
            }
            if !found {
                return false;
            }
        }
        while b >= low && self.farther(at, d) {
            self.put(at, d);
            b = b.wrapping_sub(1);
            at = at.wrapping_sub(1);
            step = step.wrapping_sub(GROWTH);
            d = d.wrapping_sub(step);
        }
        found
    }

    /// 緑の向きの走査。`restart` のときだけ全ての範囲を走る。一つでも書けば真。
    fn green(&mut self, restart: bool) -> bool {
        let (low, high) = (0, if restart { 31 } else { 0 });
        if restart {
            self.walk.ghere = self.home[0];
            self.walk.ginc = self.first[0];
        }
        let mut g = self.walk.ghere;
        let mut found = false;
        let (mut distance, mut step, mut at) = (self.walk.rdist, self.walk.ginc, self.walk.gptr);
        self.walk.gdist = self.walk.rdist;
        self.walk.bptr = self.walk.gptr;
        let mut first = true;
        while g <= high {
            if self.blue(first) {
                if !found {
                    if g > self.walk.ghere {
                        self.walk.ghere = g;
                        self.walk.gptr = at;
                        self.walk.rdist = distance;
                        self.walk.ginc = step;
                    }
                    found = true;
                }
            } else if found {
                break;
            }
            distance = distance.wrapping_add(step);
            g = g.wrapping_add(1);
            self.walk.bptr = self.walk.bptr.wrapping_add(32);
            at = at.wrapping_add(32);
            self.walk.gdist = self.walk.gdist.wrapping_add(step);
            step = step.wrapping_add(GROWTH);
            first = false;
        }
        let mut step = self.walk.ginc.wrapping_sub(GROWTH);
        let mut g = self.walk.ghere.wrapping_sub(1);
        let mut distance = self.walk.rdist.wrapping_sub(step);
        self.walk.gdist = distance;
        self.walk.bptr = self.walk.gptr.wrapping_sub(32);
        let mut at = self.walk.bptr;
        let mut first = true;
        while g >= low {
            if self.blue(first) {
                if !found {
                    self.walk.ghere = g;
                    self.walk.gptr = at;
                    self.walk.rdist = distance;
                    self.walk.ginc = step;
                    found = true;
                }
            } else if found {
                break;
            }
            step = step.wrapping_sub(GROWTH);
            g = g.wrapping_sub(1);
            distance = distance.wrapping_sub(step);
            self.walk.bptr = self.walk.bptr.wrapping_sub(32);
            at = at.wrapping_sub(32);
            self.walk.gdist = self.walk.gdist.wrapping_sub(step);
            first = false;
        }
        found
    }
}

impl Colormap {
    /// 色表 (赤・緑・青の順の色) の逆引きの表。番号は 256 個まで。
    ///
    /// # 契約
    /// - 後: 色ごとに、その色のますから赤・緑・青の向きに、今の色より近い間だけ書く。どの色も届かないますは `None` @test(black_and_white_leave_one_corner_unwritten) @test(the_sixteen_system_colours_match_windows)
    #[must_use]
    pub fn new(palette: &[[u8; 3]]) -> Colormap {
        let mut dist = vec![u32::MAX; CELLS];
        let mut cells = vec![None; CELLS];
        let mut walk = Walk::default();
        for (&[red, green, blue], index) in palette.iter().zip(0_u8..=u8::MAX) {
            let values = [red, green, blue].map(i64::from);
            let [rc, gc, bc] = [red, green, blue].map(|value| i64::from(value >> 3));
            let mut distance = 0_i64;
            for value in values {
                let off = (value & (SIDE - 1)).wrapping_sub(SIDE / 2);
                distance = distance.wrapping_add(off.wrapping_mul(off));
            }
            // 色のますから一つ上のますへの距離の差: 2 × ((ます + 1) × 64 - 8 × 値)。
            let [ri, gi, bi] = values.map(|value| (value & !(SIDE - 1)).wrapping_add(SIDE).wrapping_sub(value).wrapping_mul(2 * SIDE));
            let home = rc << 10 | gc << 5 | bc;
            let mut filling = Filling { dist: &mut dist, cells: &mut cells, index, home: [gc, bc], first: [gi, bi], walk };
            // 上の向き。
            filling.walk.rdist = distance;
            filling.walk.gptr = home;
            let mut step = ri;
            let mut found = false;
            for r in rc..32 {
                if filling.green(r == rc) {
                    found = true;
                } else if found {
                    break;
                }
                filling.walk.gptr = filling.walk.gptr.wrapping_add(1024);
                filling.walk.rdist = filling.walk.rdist.wrapping_add(step);
                step = step.wrapping_add(GROWTH);
            }
            // 下の向き。
            let mut step = ri.wrapping_sub(GROWTH);
            filling.walk.rdist = distance.wrapping_sub(step);
            filling.walk.gptr = home.wrapping_sub(1024);
            let mut first = true;
            for _ in 0..rc {
                if filling.green(first) {
                    found = true;
                } else if found {
                    break;
                }
                filling.walk.gptr = filling.walk.gptr.wrapping_sub(1024);
                step = step.wrapping_sub(GROWTH);
                filling.walk.rdist = filling.walk.rdist.wrapping_sub(step);
                first = false;
            }
            walk = filling.walk;
        }
        Colormap { cells }
    }

    /// 5 ビットの赤・緑・青のますの番号。書かれないますは `None`。
    ///
    /// # 契約
    /// - 後: 上の通り。32 以上の値は下の 5 ビット @test(black_and_white_leave_one_corner_unwritten)
    #[must_use]
    pub fn get(&self, Rgb { red, green, blue }: Rgb) -> Option<u8> {
        let at = usize::from(red & 31) << 10 | usize::from(green & 31) << 5 | usize::from(blue & 31);
        self.cells.get(at).copied().flatten()
    }
}

#[cfg(test)]
mod tests;
