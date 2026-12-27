//! 円柱の呼び出しの列。

use super::*;

/// 円柱の分割。
#[derive(Clone, Copy)]
pub(super) struct Tube {
    /// 引数 (周の分割の数は打ち切った後)。
    pub(super) cylinder: Cylinder,
    /// 法線の xy の長さ (向きの符号つき)。
    pub(super) lean: f64,
    /// 法線の z (向きの符号なし)。
    pub(super) rise: f32,
}

impl Tube {
    /// 軸の向きの所 `stack` の高さと半径。
    ///
    /// # 契約
    /// - 後: 両端の間を等しく分けた値 @test(windows_issues_the_same_calls)
    pub(super) fn level(self, stack: i32) -> [f32; 2] {
        let Cylinder { base, top, height, stacks, .. } = self.cylinder;
        let shrink = narrow(base - top);
        let high = narrow(f64::from(stack) * height / f64::from(stacks));
        let wide = narrow(base - f64::from(shrink) * f64::from(ratio([stack, stacks])));
        [high, wide]
    }

    /// 所 `slice`・`stack` の頂点。
    ///
    /// # 契約
    /// - 後: 高さと半径の輪の上の点 @test(windows_issues_the_same_calls)
    pub(super) fn point(self, [slice, stack]: [i32; 2]) -> [f32; 3] {
        let across = Ring { slices: self.cylinder.slices }.corner(slice);
        let [high, wide] = self.level(stack);
        [wide * across.sine, wide * across.cosine, high]
    }

    /// テクスチャの座標。
    ///
    /// # 契約
    /// - 後: 周は 1 から引き、軸の向きはそのままの割合 @test(windows_issues_the_same_calls)
    pub(super) fn coords(self, [slice, stack]: [i32; 2]) -> [f32; 2] {
        [1.0 - ratio([slice, self.cylinder.slices]), ratio([stack, self.cylinder.stacks])]
    }

    /// 側面の法線。`shift` は分割の幅で数えたずれ、`up` は z (内向きでも Windows の glu32 は z の向きを変えない)。
    ///
    /// # 契約
    /// - 後: 傾きの長さを掛けた周の向きと `up` @test(windows_issues_the_same_calls)
    pub(super) fn normal(self, slice: i32, shift: f64, up: f32) -> [f32; 3] {
        let slices = self.cylinder.slices;
        let across = Turn::scaled(around([if slice == slices { 0 } else { slice }, slices], shift), self.lean);
        [across.sine, across.cosine, up]
    }
}

impl<S: Sink> Pen<'_, S> {
    /// 円柱の一つの頂点。テクスチャの座標の後に位置。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn tube_point(&mut self, tube: Tube, at: [i32; 2]) -> Result<(), S::Stop> {
        self.texture(tube.coords(at))?;
        self.vertex(tube.point(at))
    }

    /// 頂点ごとの法線の作り方に合わせた側面の法線。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn side_normal(&mut self, tube: Tube, slice: i32) -> Result<(), S::Stop> {
        match self.quadric.normals {
            Normals::Smooth => self.normal(tube.normal(slice, 0.0, tube.rise)),
            Normals::Flat => self.normal(tube.normal(slice, 0.5, tube.rise)),
            Normals::None => Ok(()),
        }
    }

    /// 塗った円柱。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn solid_tube(&mut self, tube: Tube) -> Result<(), S::Stop> {
        let outside = self.quadric.orientation == Orientation::Outside;
        for stack in 0..tube.cylinder.stacks {
            self.begin(Outline::Quads)?;
            let next = stack.saturating_add(1);
            let one = if outside { stack } else { next };
            let two = if outside { next } else { stack };
            for slice in 0..=tube.cylinder.slices {
                self.side_normal(tube, slice)?;
                self.tube_point(tube, [slice, one])?;
                self.tube_point(tube, [slice, two])?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 点の円柱。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn dotted_tube(&mut self, tube: Tube) -> Result<(), S::Stop> {
        self.begin(Outline::Points)?;
        for slice in 0..tube.cylinder.slices {
            if self.quadric.normals != Normals::None {
                self.normal(tube.normal(slice, 0.0, tube.rise))?;
            }
            for stack in 0..=tube.cylinder.stacks {
                self.tube_point(tube, [slice, stack])?;
            }
        }
        self.end()
    }

    /// 線と輪郭の円柱: 輪の後に軸の向きの線。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn wire_tube(&mut self, tube: Tube) -> Result<(), S::Stop> {
        let Cylinder { slices, stacks, .. } = tube.cylinder;
        if self.quadric.style == DrawStyle::Line {
            for stack in 1..stacks {
                self.hoop(tube, stack)?;
            }
        }
        self.hoop(tube, 0)?;
        self.hoop(tube, stacks)?;
        for slice in 0..slices {
            if self.quadric.normals != Normals::None {
                self.normal(tube.normal(slice, 0.0, 0.0))?;
            }
            self.begin(Outline::Strip)?;
            for stack in 0..=stacks {
                self.tube_point(tube, [slice, stack])?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 円柱。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn cylinder(&mut self, tube: Tube) -> Result<(), S::Stop> {
        match self.quadric.style {
            DrawStyle::Fill => self.solid_tube(tube),
            DrawStyle::Point => self.dotted_tube(tube),
            DrawStyle::Line | DrawStyle::Silhouette => self.wire_tube(tube),
        }
    }

    /// 円柱の一つの輪。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn hoop(&mut self, tube: Tube, stack: i32) -> Result<(), S::Stop> {
        self.begin(Outline::Strip)?;
        for slice in 0..=tube.cylinder.slices {
            self.side_normal(tube, slice)?;
            self.tube_point(tube, [slice, stack])?;
        }
        self.end()
    }
}
