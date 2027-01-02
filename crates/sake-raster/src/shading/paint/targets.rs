//! 色の描く先。画素シェーダーの出力のレジスタと同じ番号の口に結び付いた面へ、同じ画素を一度に書く。

use smallvec::SmallVec;
use super::*;
use super::super::wire::Cover;

/// 色の描く先の一つと、そこへの書き方。
#[derive(Debug, Save)]
pub struct Coloring {
    /// 描く先の口の番号。画素シェーダーの出力のレジスタの番号と同じ。
    pub register: usize,
    /// 描く先の面を持つ中身の番号 ([`Draw::planes`] の並び)。
    pub plane: usize,
    /// 描く先の面。
    pub surface: Slab,
    /// 画素の並び。
    pub pixels: Pixels,
    /// 書き方。
    pub merge: Merge,
}

impl Draw {
    /// 画素シェーダーを WGSL で走らせられるか。
    ///
    /// # 契約
    /// - 後: [`Recipe::translatable`] の答え @test(sake::guests d3d11fetch::the_default_host_matches_windows)
    pub(in crate::shading) fn translatable(&self) -> bool {
        self.pixel.code.translatable()
    }

    /// 色の描く先の中身の数。深さの面の中身は、この次の番号。
    ///
    /// # 契約
    /// - 後: 色の描く先の中身の番号は全てこれより小さい @test(sake::guests d3d11mrt::the_default_host_matches_windows)
    #[must_use]
    pub fn planes(&self) -> usize {
        let mut count = 0;
        for coloring in &self.colors {
            count = count.max(coloring.plane.saturating_add(1));
        }
        count
    }

    /// 色の描く先が、出力の 0 番を受ける一つだけなら、その書き方。
    ///
    /// # 契約
    /// - 拒む: 描く先が一つでないか、0 番の口でないか、シェーダーがその出力を書かなければ `None`
    /// - 後: その書き方 @test(cases_run_on_the_cpu)
    pub(in crate::shading) fn single(&self) -> Option<&Coloring> {
        let [only] = self.colors.as_slice() else { return None };
        (only.register == 0 && self.pixel.code.writes(0)).then_some(only)
    }

    /// 覆う画素 `wanted` の色を、シェーダーの出力 `outputs` から、書く描く先の全てに混ぜる。出力を宣言していない口の描く先は変えない。
    ///
    /// # 契約
    /// - 後: `wanted` の画素の、出力を宣言した口の面だけが変わる @test(sake::guests d3d11mrt::the_default_host_matches_windows)
    pub(super) fn color(&self, places: Quads, wanted: [bool; LANES], outputs: &[Register], colors: &mut [Vec<u8>]) {
        for Coloring { register, plane, surface, pixels, merge } in &self.colors {
            if !self.pixel.code.writes(*register) {
                continue;
            }
            let (Some([red, green, blue, alpha]), Some(color)) = (outputs.get(*register), colors.get_mut(*plane)) else { continue };
            let sources = red.iter().zip(green).zip(blue.iter().zip(alpha));
            for ((wanted, [x, y]), ((red, green), (blue, alpha))) in wanted.into_iter().zip(places.each()).zip(sources) {
                if wanted {
                    let column = usize::from(x);
                    let line = surface.line(color, usize::from(y), column..column.saturating_add(1), pixels.size());
                    merge.pixel(*pixels, [*red, *green, *blue, *alpha], line);
                }
            }
        }
    }

    /// 少ない三角形で、色の描く先 `plane` の全ての画素を塗り替えるか。
    ///
    /// # 契約
    /// - 後: 真なら、その中身の前の色は答えに現れない @test(a_drawn_square_samples_an_unpainted_target)
    #[must_use]
    pub fn covers(&self, plane: usize) -> bool {
        /// 確かめる三角形の番号の数の限り。
        const FEW: usize = 6;
        /// 置き場を確保せずに持つ、塗る三角形の数 (2 つの三角形を切り分けた分)。
        const FACES: usize = 14;
        let mut sharing = self.colors.iter().filter(|coloring| coloring.plane == plane);
        // 一つの中身を二つの口が分け持つと、一つの面を塗り替えても他の面の前の色が残る。
        let (Some(Coloring { register, surface, merge, .. }), None) = (sharing.next(), sharing.next()) else { return false };
        let [across, down] = &self.bounds;
        let tested = self.deep.as_ref().is_some_and(|(_, test)| !test.always());
        if self.indices.len() > FEW || !merge.replaces() || !self.pixel.code.writes(*register) || self.pixel.code.discards || self.alpha_coverage || tested || *across != (0..surface.width) || *down != (0..surface.height) {
            return false;
        }
        let mut outlines: SmallVec<[Cover; FACES]> = SmallVec::new();
        self.each(|face, _| outlines.push(face.outline));
        (0..i64::from(surface.height)).all(|y| {
            let mut spans: SmallVec<[(i64, i64); FACES]> = outlines.iter().map(|outline| outline.span(y, i64::from(surface.width))).map(|span| (span.start, span.end)).collect();
            spans.sort_unstable();
            // 左から続けて塗れた所の端。
            spans.into_iter().fold(0, |reached, (start, end)| if start <= reached { reached.max(end) } else { reached }) >= i64::from(surface.width)
        })
    }
}
