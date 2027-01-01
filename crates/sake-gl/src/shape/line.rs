//! 線を描く (kikizake の opengl の line-*・lines-*・smooth-5・persp-more-*・raster-open-*、Windows 実機)。

use crate::shape::stroke::Along;
use sake_num::{Absent, OrAbsent};

use crate::enable::Cap;
use crate::frame::indexed;
use crate::frame::pen::{Distance, Fragment, Rounding, Figure};
use crate::light::Scales;
use crate::names::{DestFactor, HintMode, HintTarget, SourceFactor};
use crate::number::{narrow, octet, unsigned};
use crate::shape::corner::{Corner, within_planes, within_view};
use crate::shape::fill::held;
use crate::shape::grid::Window;
use crate::shape::painter::Painter;
use crate::shape::seam::Seam;
use crate::shape::smooth::{Place, covered_index};
use crate::shape::fill::Ties;
use crate::shape::stroke::{GdiLine, Stroke, snapped, Width, slid, stippled};
use crate::shape::thread::{Dashes, End, flecks, specks, thickness, upper, within};

/// 平らに塗る線の描き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Course {
    /// GDI の線。
    Gdi,
    /// 初めの端の色の、他と同じ線。
    First,
    /// 終わりの端の色の、他と同じ線。
    Second,
}

impl Painter<'_> {
    /// 太さの画素の数。
    ///
    /// # 契約
    /// - 後: 1 から 10 に止めて丸めた太さ @test(sake-gl shape::tests::lines_take_their_course)
    fn thick(&self) -> u32 {
        unsigned((self.groups.line.width.clamp(1.0, 10.0) + 0.5).floor())
    }

    /// 平らに塗る線の描き方。
    ///
    /// # 契約
    /// - 後: 画素ごとの演算が無ければ [`Course::Gdi`]。アルファの無い面の、GL_LINE_SMOOTH か、奥行きかはさみの検査だけの細い線は初めの色、他は終わりの色 @test(sake::guests glline::the_default_host_matches_windows)
    fn course(&self) -> Course {
        let smooth = self.has(Cap::LineSmooth);
        let tested = self.has(Cap::DepthTest) || self.has(Cap::ScissorTest);
        let worked = [Cap::LineStipple, Cap::Blend, Cap::Fog, Cap::StencilTest, Cap::AlphaTest, Cap::ColorLogicOp, Cap::IndexLogicOp].iter().any(|cap| self.has(*cap)) || self.groups.color.mask.contains(&0) || self.is_dressed();
        if !(smooth || tested || worked) {
            Course::Gdi
        } else if self.thick() == 1 && self.format.alpha_bits() == 0 && (smooth || !worked) {
            Course::First
        } else {
            Course::Second
        }
    }

    /// GL_LINE_SMOOTH の線を滑らかに描くか。
    ///
    /// # 契約
    /// - 後: 平らに塗るときと、霧か奥行きの検査が入っているときは偽 @test(sake-gl shape::tests::lines_take_their_course)
    pub(super) fn is_threaded(&self) -> bool {
        self.has(Cap::LineSmooth) && (self.is_dressed() || (!self.is_flat() && !self.has(Cap::Fog) && !self.has(Cap::DepthTest)))
    }

    /// 線の準備の傾きを文脈に残す。
    ///
    /// # 契約
    /// - 後: 右の画素への変わり方だけが替わる @test(sake-gl shape::tests::lines_take_their_course)
    const fn keep(&mut self, seam: Option<&Seam>) {
        if let Some(seam) = seam {
            self.slopes.across = seam.slope();
        }
    }

    /// 頂点 `ends` を結ぶ線を描く。`fresh` なら破線を始めから数える。奥行きに `lift` を足す。
    ///
    /// # 契約
    /// - 後: glClipPlane の面で切ってから、塗り方と状態で決まる道の線 @test(sake-gl shape::tests::lines_take_their_course)
    #[flux_rs::spec(fn(&mut Self, [Corner; 2], bool, f32))]
    pub(super) fn segment(&mut self, ends: [Corner; 2], fresh: bool, lift: f32) {
        self.lay_along(&ends);
        let Some(cut) = within_planes(ends) else { return };
        if self.sample.is_some() {
            let flat = self.is_flat();
            let [first, second] = if flat { let ([a, b], [c, d]) = (cut, ends); [Corner { color: c.color, ..a }, Corner { color: d.color, ..b }] } else { cut };
            let [_, last] = [first, second];
            let ends = [first, second].map(|corner| Corner { color: self.fogged(&if flat { Corner { color: last.color, ..corner } } else { corner }), ..corner });
            self.ribbon(ends);
            return;
        }
        if self.is_threaded() {
            let (scales, [_, last]) = (self.scales(), ends);
            let seam = self.is_dressed().then(|| Seam::new(&within_view(cut).absent(Absent::Omitted, cut), (&self.window, self.first_unit()), None, self.has(Cap::Fog), self.slopes.up));
            self.keep(seam.as_ref());
            // テクスチャを貼る平らな線は、終わりの端の色。
            let ends = cut.map(|corner| End::new(&if self.is_flat() { Corner { color: last.color, ..corner } } else { corner }, scales));
            self.thread(ends, fresh, seam);
            return;
        }
        let flat = self.is_flat();
        let [first, second] = if flat {
            let ([a, b], [c, d]) = (cut, ends);
            [Corner { color: c.color, ..a }, Corner { color: d.color, ..b }]
        } else {
            cut
        };
        let colors = [self.fogged(&first), self.fogged(&second)];
        let [one, other] = colors;
        let course = (flat || self.has(Cap::LineSmooth)).then(|| self.course());
        // 初めの色の道は、8 ビットの成分を四捨五入する。
        let rounding = if course == Some(Course::First) && self.span() == Rounding::Nearest { Rounding::Half } else { self.span() };
        let [from, to] = match course {
            Some(Course::Gdi) => {
                self.gdi_line([first, second]);
                return;
            }
            Some(Course::First) => [one; 2],
            Some(Course::Second) => [other; 2],
            None => colors,
        };
        self.stroke([Corner { color: from, ..first }, Corner { color: to, ..second }], lift, rounding);
    }

    /// 破線の次の画素を描くか。数を一つ進める。
    ///
    /// # 契約
    /// - 後: 破線が切れていれば真で、数えない @test(sake-gl shape::tests::lines_take_their_course)
    fn is_dashed_on(&mut self) -> bool {
        if !self.has(Cap::LineStipple) {
            return true;
        }
        let count = self.counted;
        self.counted = count.wrapping_add(1);
        stippled(self.groups.line.pattern, self.groups.line.factor, count)
    }

    /// 色の決まった端 `ends` を結ぶ線を、画素ごとの検査を通して描く。奥行きに `lift` を足す。
    ///
    /// # 契約
    /// - 後: 奥行きの同じ一色の細い線は切らずに、他は見える範囲で切って、[`Stroke`] の画素を描く。横切る向きに隠れた画素も、色と破線を進める @test(sake-gl shape::tests::hidden_pixels_move_the_line_forward) @test(sake-gl shape::tests::lines_take_their_course) @test(sake-gl shape::tests::slanted_shapes_change_their_depth)
    #[flux_rs::spec(fn(&mut Self, [Corner; 2], f32, Rounding))]
    pub(super) fn stroke(&mut self, ends: [Corner; 2], lift: f32, plain: Rounding) {
        self.lay_along(&ends);
        let ([from, to], thick) = (ends, self.thick());
        let mixed = from.color != to.color;
        let ([left, top, near, w], [_, _, far, v]) = (from.clip, to.clip);
        let level = thick == 1 && !mixed && w == 1.0 && v == 1.0 && near == far && (-1.0..=1.0).contains(&near);
        let Some([from, to]) = (if level { Some(ends) } else { within_view(ends) }) else { return };
        let ([x0, y0], [x1, y1]) = (self.window.place(from.clip), self.window.place(to.clip));
        let upright = (y1 - y0).abs() > (x1 - x0).abs();
        let edge = self.window.spot([-1.0, 1.0, 0.0, 1.0]);
        let width = if self.has(Cap::LineSmooth) {
            Width::Pair
        } else if thick > 1 && upright && left <= -w {
            Width::Entering(thick, edge.x)
        } else if thick > 1 && !upright && top >= w {
            Width::Entering(thick, edge.y)
        } else {
            Width::Pixels(thick)
        };
        let (first, last) = (self.window.spot(from.clip), self.window.spot(to.clip));
        let axis = match (self.ties, width) {
            (Ties::Direct3d { upper }, Width::Pixels(..=1)) => Stroke::on_axis(snapped([x0, y0]), snapped([x1, y1]), upper),
            (Ties::Direct3d { .. } | Ties::Generic, Width::Pixels(_) | Width::Entering(..) | Width::Pair) => None,
        };
        let Some(stroke) = axis.or_else(|| Stroke::new(first, last, width)) else { return };
        let depths = [from, to].map(|corner| {
            let [_, _, z] = Window::divide(corner.clip);
            self.window.depth(z) + lift
        });
        let [depth, end] = depths;
        let slanted = depth != end && self.has(Cap::DepthTest);
        let seen = self.visible;
        let (along, across) = if stroke.upright { ((seen.bottom, seen.top), (seen.left, seen.right)) } else { ((seen.left, seen.right), (seen.bottom, seen.top)) };
        let begun = stroke.run(0).at;
        let seam = self.is_dressed().then(|| Seam::new(&[from, to], (&self.window, self.first_unit()), (level && depth == end).then_some(begun), self.has(Cap::Fog), self.slopes.up));
        self.keep(seam.as_ref());
        for at in stroke.steps(i64::from(along.0)..i64::from(along.1)) {
            let run = stroke.run(at);
            // 横切る向きに隠れた画素も、破線の数と色の歩みに入る。
            let (true, Ok(at)) = (self.is_dashed_on(), u32::try_from(run.at)) else { continue };
            let worn = seam.map(|seam| seam.at(run.at));
            let colors = [from.color, to.color];
            let (color, rounding) = match (mixed, self.ties) {
                (false, _) => (to.color, plain),
                (true, Ties::Generic) => (stroke.color(colors, Along { from: begun, at: run.at }), Rounding::Floor),
                (true, Ties::Direct3d { .. }) => (stroke.centred(colors, run.at), Rounding::Floor),
            };
            let distance = if slanted { Distance::Stored(stroke.depth(depths, Along { from: begun, at: run.at }, self.format.depth)) } else { Distance::Window(depth) };
            for pixel in held(run.first..run.end, across.0..across.1) {
                let (x, y) = if stroke.upright { (pixel, at) } else { (at, pixel) };
                self.pen.put_on(&Fragment { x, y, color, distance, rounding, figure: Figure::Line }, worn.as_ref());
            }
        }
    }

    /// 頂点 `ends` を結ぶ平らな線を、GDI の線として描く。
    ///
    /// # 契約
    /// - 後: 切る前の終わりの端の色の [`GdiLine`] の画素。太い線は、一画素ごとに横切る向きに太さの数の画素 @test(sake-gl shape::tests::lines_take_their_course)
    #[flux_rs::spec(fn(&mut Self, [Corner; 2]))]
    fn gdi_line(&mut self, ends: [Corner; 2]) {
        let Some(cut) = within_view(ends) else { return };
        let ([_, last], [_, Corner { color, .. }], [wide, high]) = (cut, ends, self.size);
        let places = cut.map(|corner| {
            let [x, y] = self.window.place(corner.clip);
            [x, f64::from(high) - y]
        });
        let flats = cut.map(|corner| {
            let [x, y, _] = Window::divide(corner.clip);
            [f64::from(x), -f64::from(y)]
        });
        let ([[x0, y0], [x1, y1]], [_, _, z]) = (places, Window::divide(last.clip));
        let (level, distance) = ((x1 - x0).abs() >= (y1 - y0).abs(), Distance::Window(self.window.depth(z)));
        let thick = i64::from(self.thick());
        let before = thick.saturating_sub(1) >> 1;
        let line = GdiLine::new(places, flats);
        for at in 0..line.length() {
            let [x, down] = line.pixel(at);
            let whole = |at: i64| (at, at.saturating_add(1));
            let run = |at: i64| (at.saturating_sub(before), at.saturating_sub(before).saturating_add(thick));
            let ((left, right), (top, bottom)) = if level { (whole(x), run(down)) } else { (run(x), whole(down)) };
            for down in held(top..bottom, 0..high) {
                for x in held(left..right, 0..wide) {
                    self.pen.put_keeping_alpha(&Fragment { x, y: high.saturating_sub(1).saturating_sub(down), color, distance, rounding: self.span(), figure: Figure::Line });
                }
            }
        }
    }

    /// 滑らかな形の色に掛ける、成分の倍率。
    ///
    /// # 契約
    /// - 後: 番号の形式では 1 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    pub(super) fn scales(&self) -> [f32; 4] {
        Scales::drawn(self.format).get()
    }

    /// 細い滑らかな線の速い道を通るか。
    ///
    /// # 契約
    /// - 後: アルファの無い色の面への、太さ 1 の、破線でない、検査とマスクとビットの演算の無い線だけ真。混ぜ方は (SRC_ALPHA, ONE_MINUS_SRC_ALPHA) か (SRC_ALPHA, ONE) @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    fn is_fast(&self) -> bool {
        let color = &self.groups.color;
        let worked = [Cap::LineStipple, Cap::ScissorTest, Cap::StencilTest, Cap::ColorLogicOp].iter().any(|cap| self.has(*cap)) || color.mask.contains(&0);
        let simple = !self.has(Cap::Blend) || !color.modern.is_extended() && matches!(color.blend, (SourceFactor::SrcAlpha, DestFactor::OneMinusSrcAlpha | DestFactor::One));
        !indexed(self.format) && self.format.alpha_bits() == 0 && self.thick() == 1 && !worked && simple && self.groups.hints.get(HintTarget::LineSmooth) != HintMode::Nicest
    }

    /// 端 `ends` を結ぶ滑らかな線を描く。`fresh` なら破線を始めから数える。
    ///
    /// # 契約
    /// - 後: 見える範囲で切った線の、掛かっている割合をアルファに掛けた画素 @test(sake-gl shape::tests::smooth_shapes_cover_their_edges)
    #[flux_rs::spec(fn(&mut Self, [End; 2], bool, Option<Seam>))]
    pub(super) fn thread(&mut self, ends: [End; 2], fresh: bool, seam: Option<Seam>) {
        let Some((ends, cut)) = within(ends) else { return };
        let (area, [wide, high]) = (self.groups.viewport.area, self.size);
        let ([from, to], [from_cut, to_cut]) = (ends, cut);
        let place = |end: End, cut: bool| {
            let place = Place::new(end.clip, area, high);
            if cut { place.inside(area, high) } else { place }
        };
        let (places, colors) = ([place(from, from_cut), place(to, to_cut)], [from.color, to.color]);
        let slope = (seam.is_some() && self.has(Cap::DepthTest)).then(|| {
            let (a, b) = (self.window.spot(from.clip), self.window.spot(to.clip));
            let depths = ends.map(|end| {
                let [_, _, z] = Window::divide(end.clip);
                self.window.depth(z)
            });
            (depths, if b.y.past(a.y).saturating_abs() > b.x.past(a.x).saturating_abs() { [a.y, b.y] } else { [a.x, b.x] })
        });
        // 面の下の画素は無い。
        let (row, [red_bits, ..]) = (|down: u32| high.checked_sub(1).and_then(|last| last.checked_sub(down)), self.format.channels());
        if seam.is_none() && self.is_fast() {
            let (small, blending) = (red_bits.0 < 8, self.has(Cap::Blend));
            let fine = small && (blending || self.has(Cap::Dither));
            let [_, _, _, scale] = self.scales();
            flecks(places, colors, scale, self.size, |fleck| {
                let Some(y) = row(fleck.down) else { return };
                let [red, green, blue] = fleck.color.map(|part| if fine { narrow(f64::from(part) / 65536.0) } else { f32::from(upper(part)) });
                let weight = octet(u32::from(fleck.weight).saturating_mul(u32::from(fleck.alpha)) >> 8);
                let rounding = if small && !blending { Rounding::Scaled } else { Rounding::Weighted(weight) };
                self.pen.put(&Fragment { x: fleck.x, y, color: [red, green, blue, 0.0], distance: Distance::Window(0.0), rounding, figure: Figure::Line });
            });
            return;
        }
        let dashes = self.has(Cap::LineStipple).then(|| Dashes { pattern: self.groups.line.pattern, factor: self.groups.line.factor, phase: if fresh { crate::shape::thread::Phase::default() } else { self.phase } });
        if let Some(dashes) = dashes {
            let [from, to] = places;
            self.phase = dashes.after(from, to);
        }
        let numbered = indexed(self.format);
        let colors = if numbered { colors.map(|[index, ..]| [index, 0.0, 0.0, 1.0]) } else { colors };
        specks(places, colors, thickness(self.groups.line.width), dashes, |speck| {
            let Some(y) = row(speck.down) else { return };
            let [index, _, _, cover] = speck.color;
            let (color, rounding) = if numbered { ([covered_index(index, cover), 0.0, 0.0, 0.0], Rounding::Image) } else { (speck.color, Rounding::Scaled) };
            let distance = slope.map(|(depths, ends)| {
                let [first, _] = ends;
                Distance::Stored(slid(depths, ends, first.pixel(), speck.steps, self.format.depth))
            }).absent(Absent::Unset, Distance::Window(0.0));
            self.pen.put_on(&Fragment { x: speck.x, y, color, distance, rounding, figure: Figure::Line }, seam.map(|seam| seam.along(speck.steps)).as_ref());
        });
        debug_assert!(wide > 0, "描ける範囲が空なら描き始めない");
    }
}
