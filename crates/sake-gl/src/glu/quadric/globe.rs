//! 球の呼び出しの列。

use super::*;

/// 球の分割。
#[derive(Clone, Copy)]
pub(super) struct Globe {
    /// 半径。
    pub(super) radius: f64,
    /// 周の分割の数。
    pub(super) slices: i32,
    /// 軸の向きの分割の数。
    pub(super) stacks: i32,
}

impl Globe {
    /// 緯度の所 `at` (`shift` は分割の幅で数えたずれ) の角の正弦と余弦。
    ///
    /// # 契約
    /// - 後: 角 π (at - shift) / stacks の正弦と余弦 @test(windows_issues_the_same_calls)
    pub(super) fn latitude(self, at: i32, shift: f64) -> Turn {
        Turn::of(self.angle(at, shift))
    }

    /// 緯度の所 `at` の角。
    ///
    /// # 契約
    /// - 後: π (at - shift) / stacks を単精度に丸めた値 @test(windows_issues_the_same_calls)
    pub(super) fn angle(self, at: i32, shift: f64) -> f32 {
        narrow(core::f64::consts::PI * (f64::from(at) - shift) / f64::from(self.stacks))
    }

    /// 頂点。両端の輪の半径は 0。
    ///
    /// # 契約
    /// - 後: 経度 `slice`・緯度 `stack` の点 @test(windows_issues_the_same_calls)
    pub(super) fn point(self, [slice, stack]: [i32; 2]) -> [f32; 3] {
        let across = Ring { slices: self.slices }.corner(slice);
        // 半径を掛けるのは、法線の表と違って単精度に丸める前の正弦と余弦。
        let up = Turn::scaled(self.angle(stack, 0.0), self.radius);
        let wide = if stack == 0 || stack == self.stacks { 0.0 } else { up.sine };
        let high = up.cosine;
        [wide * across.sine, wide * across.cosine, high]
    }

    /// テクスチャの座標。
    ///
    /// # 契約
    /// - 後: 周と軸の向きの割合を 1 から引いた値 @test(windows_issues_the_same_calls)
    pub(super) fn coords(self, [slice, stack]: [i32; 2]) -> [f32; 2] {
        [1.0 - ratio([slice, self.slices]), 1.0 - ratio([stack, self.stacks])]
    }

    /// 経度と緯度の向きから法線を作る。
    ///
    /// # 契約
    /// - 後: 向きの符号を掛けた単位の法線 @test(windows_issues_the_same_calls)
    pub(super) fn direction(across: Turn, up: Turn, sign: f32) -> [f32; 3] {
        let (sine, cosine) = (sign * up.sine, sign * up.cosine);
        [across.sine * sine, across.cosine * sine, cosine]
    }

    /// 頂点の法線。
    ///
    /// # 契約
    /// - 後: 頂点の向き @test(windows_issues_the_same_calls)
    pub(super) fn smooth(self, [slice, stack]: [i32; 2], sign: f32) -> [f32; 3] {
        Globe::direction(Ring { slices: self.slices }.corner(slice), self.latitude(stack, 0.0), sign)
    }

    /// 面の法線。
    ///
    /// # 契約
    /// - 後: 面の中ほどの向き @test(windows_issues_the_same_calls)
    pub(super) fn flat(self, [slice, stack]: [i32; 2], sign: f32) -> [f32; 3] {
        Globe::direction(Ring { slices: self.slices }.face(slice), self.latitude(stack, 0.5), sign)
    }
}

impl<S: Sink> Pen<'_, S> {
    /// 球の一つの頂点。テクスチャの座標の後に位置。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn globe_point(&mut self, globe: Globe, at: [i32; 2]) -> Result<(), S::Stop> {
        self.texture(globe.coords(at))?;
        self.vertex(globe.point(at))
    }

    /// 塗った球の、テクスチャの無いときの北か南の扇。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn cap(&mut self, globe: Globe, south: bool) -> Result<(), S::Stop> {
        let Quadric { normals, orientation, .. } = self.quadric;
        let sign = sign(orientation);
        let (pole, rim, face) = if south { (globe.stacks, globe.stacks.saturating_sub(1), globe.stacks) } else { (0, 1, 1) };
        if normals == Normals::Smooth {
            // 南の極の法線は、Windows の glu32 も軸の向きの分割の数の所の経度の値を使う。
            let slice = if south { globe.stacks } else { 0 };
            let across = if slice < globe.slices { Ring { slices: globe.slices }.corner(slice) } else { Ring { slices: globe.slices }.corner(0) };
            self.normal(Globe::direction(across, globe.latitude(pole, 0.0), sign))?;
        }
        self.begin(Outline::Fan)?;
        let height = narrow(globe.radius);
        self.vertex([0.0, 0.0, if south { -height } else { height }])?;
        let outside = orientation == Orientation::Outside;
        for step in 0..=globe.slices {
            let slice = ordered([step, globe.slices], outside == south);
            match normals {
                Normals::Smooth => self.normal(globe.smooth([slice, rim], sign))?,
                Normals::Flat => {
                    if outside == south {
                        self.normal(globe.flat([slice, face], sign))?;
                    } else if slice != globe.slices {
                        self.normal(globe.flat([slice.saturating_add(1), face], sign))?;
                    }
                }
                Normals::None => {}
            }
            self.vertex(globe.point([slice, rim]))?;
        }
        self.end()
    }

    /// 塗った球。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn solid_globe(&mut self, globe: Globe) -> Result<(), S::Stop> {
        let Quadric { normals, orientation, textured, .. } = self.quadric;
        let sign = sign(orientation);
        let (first, after) = if textured {
            (0, globe.stacks)
        } else {
            self.cap(globe, false)?;
            self.cap(globe, true)?;
            (1, globe.stacks.saturating_sub(1))
        };
        for stack in first..after {
            self.begin(Outline::Quads)?;
            let (one, two) = match orientation {
                Orientation::Outside => (stack.saturating_add(1), stack),
                Orientation::Inside => (stack, stack.saturating_add(1)),
            };
            for slice in 0..=globe.slices {
                if normals == Normals::Smooth {
                    self.normal(globe.smooth([slice, one], sign))?;
                }
                self.globe_point(globe, [slice, one])?;
                match normals {
                    Normals::Smooth => self.normal(globe.smooth([slice, two], sign))?,
                    Normals::Flat => self.normal(globe.flat([slice, stack.saturating_add(1)], sign))?,
                    Normals::None => {}
                }
                self.globe_point(globe, [slice, two])?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 線と輪郭の球: 緯線の後に経線。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn wire_globe(&mut self, globe: Globe) -> Result<(), S::Stop> {
        let sign = sign(self.quadric.orientation);
        let smooth = self.quadric.normals == Normals::Smooth;
        for stack in 1..globe.stacks {
            self.begin(Outline::Strip)?;
            for slice in 0..=globe.slices {
                if smooth {
                    self.normal(globe.smooth([slice, stack], sign))?;
                }
                self.globe_point(globe, [slice, stack])?;
            }
            self.end()?;
        }
        for slice in 0..globe.slices {
            self.begin(Outline::Strip)?;
            for stack in 0..=globe.stacks {
                if smooth {
                    self.normal(globe.smooth([slice, stack], sign))?;
                }
                self.globe_point(globe, [slice, stack])?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 点の球。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn dotted_globe(&mut self, globe: Globe) -> Result<(), S::Stop> {
        let sign = sign(self.quadric.orientation);
        let smooth = self.quadric.normals == Normals::Smooth;
        self.begin(Outline::Points)?;
        for stack in 0..=globe.stacks {
            for slice in 0..globe.slices {
                if smooth {
                    self.normal(globe.smooth([slice, stack], sign))?;
                }
                self.globe_point(globe, [slice, stack])?;
            }
        }
        self.end()
    }

    /// 球。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn sphere(&mut self, sphere: Sphere) -> Result<(), S::Stop> {
        let globe = Globe { radius: sphere.radius, slices: sphere.slices.min(MOST), stacks: sphere.stacks.min(MOST) };
        match self.quadric.style {
            DrawStyle::Fill => self.solid_globe(globe),
            DrawStyle::Point => self.dotted_globe(globe),
            DrawStyle::Line | DrawStyle::Silhouette => self.wire_globe(globe),
        }
    }
}
