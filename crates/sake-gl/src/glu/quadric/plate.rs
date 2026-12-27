//! 円盤の呼び出しの列。

use super::*;

/// 円盤の分割。角は整えた後。
#[derive(Clone, Copy)]
pub(super) struct Plate {
    /// 引数 (周の分割の数は打ち切った後、角は 0 以上 360 以下の回る角)。
    pub(super) disk: Disk,
}

impl Plate {
    /// 角を整える: -360 より小さい回る角と 360 より大きい回る角は一周。負の回る角は初めの角をずらして正にする。
    ///
    /// # 契約
    /// - 後: 回る角は 0 以上 360 以下 @test(sweeps_are_folded)
    pub(super) fn new(mut disk: Disk) -> Plate {
        if disk.sweep < -360.0 || disk.sweep > 360.0 {
            disk.sweep = 360.0;
        }
        if disk.sweep < 0.0 {
            disk.start += disk.sweep;
            disk.sweep = -disk.sweep;
        }
        disk.slices = disk.slices.min(MOST);
        Plate { disk }
    }

    /// 一周か。
    ///
    /// # 契約
    /// - 後: 回る角が 360 @test(windows_issues_the_same_calls)
    pub(super) fn closed(self) -> bool {
        self.disk.sweep == 360.0
    }

    /// 向きの数。一周でなければ、終わりの角の所も別の向き。
    ///
    /// # 契約
    /// - 後: 分割の数か、その次の数 @test(windows_issues_the_same_calls)
    pub(super) fn directions(self) -> i32 {
        if self.closed() { self.disk.slices } else { self.disk.slices.saturating_add(1) }
    }

    /// 所 `at` の向き。一周なら最後は最初と同じ。
    ///
    /// # 契約
    /// - 後: 初めの角から回る角を等しく分けた角の正弦と余弦 @test(windows_issues_the_same_calls)
    pub(super) fn corner(self, at: i32) -> Turn {
        let Disk { slices, start, sweep, .. } = self.disk;
        let at = if self.closed() && at == slices { 0 } else { at };
        let first = narrow(start / 180.0 * core::f64::consts::PI);
        Turn::of(narrow(f64::from(first) + core::f64::consts::PI * sweep / 180.0 * f64::from(at) / f64::from(slices)))
    }

    /// 内側から数えない、外側から `ring` 番目の輪の半径。
    ///
    /// # 契約
    /// - 後: 外側と内側の間を等しく分けた値 @test(windows_issues_the_same_calls)
    pub(super) fn radius(self, ring: i32) -> f32 {
        let Disk { inner, outer, loops, .. } = self.disk;
        let width = narrow(outer - inner);
        narrow(outer - f64::from(width) * f64::from(ratio([ring, loops])))
    }
}

impl<S: Sink> Pen<'_, S> {
    /// 円盤の一つの頂点。テクスチャの座標の後に位置。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn plate_point(&mut self, plate: Plate, radius: f32, slice: i32) -> Result<(), S::Stop> {
        let across = plate.corner(slice);
        let half = narrow(f64::from(radius) / plate.disk.outer / 2.0);
        self.texture([narrow(f64::from(half * across.sine) + 0.5), narrow(f64::from(half * across.cosine) + 0.5)])?;
        self.vertex([radius * across.sine, radius * across.cosine, 0.0])
    }

    /// 塗った円盤。内側の半径が 0 なら、中心の周りは扇。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn solid_plate(&mut self, plate: Plate) -> Result<(), S::Stop> {
        let Disk { inner, slices, loops, .. } = plate.disk;
        let outside = self.quadric.orientation == Orientation::Outside;
        let strips = if inner == 0.0 {
            self.begin(Outline::Fan)?;
            self.texture([0.5, 0.5])?;
            self.vertex([0.0; 3])?;
            let radius = plate.radius(loops.saturating_sub(1));
            for step in 0..=slices {
                self.plate_point(plate, radius, ordered([step, slices], !outside))?;
            }
            self.end()?;
            loops.saturating_sub(1)
        } else {
            loops
        };
        for ring in 0..strips {
            self.begin(Outline::Quads)?;
            let (one, two) = if outside { (ring, ring.saturating_add(1)) } else { (ring.saturating_add(1), ring) };
            let (one, two) = (plate.radius(one), plate.radius(two));
            for slice in 0..=slices {
                self.plate_point(plate, one, slice)?;
                self.plate_point(plate, two, slice)?;
            }
            self.end()?;
        }
        Ok(())
    }

    /// 円盤の輪。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn rim(&mut self, plate: Plate, ring: i32) -> Result<(), S::Stop> {
        self.begin(Outline::Strip)?;
        let radius = plate.radius(ring);
        for slice in 0..=plate.disk.slices {
            self.plate_point(plate, radius, slice)?;
        }
        self.end()
    }

    /// 円盤の半径の向きの線。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn spoke(&mut self, plate: Plate, slice: i32) -> Result<(), S::Stop> {
        self.begin(Outline::Strip)?;
        for ring in 0..=plate.disk.loops {
            self.plate_point(plate, plate.radius(ring), slice)?;
        }
        self.end()
    }

    /// 点の円盤。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn dotted_plate(&mut self, plate: Plate) -> Result<(), S::Stop> {
        self.begin(Outline::Points)?;
        for slice in 0..plate.directions() {
            for ring in 0..=plate.disk.loops {
                self.plate_point(plate, plate.radius(ring), slice)?;
            }
        }
        self.end()
    }

    /// 線の円盤。内側と外側の半径が同じなら一つの輪。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn wire_plate(&mut self, plate: Plate) -> Result<(), S::Stop> {
        if plate.disk.inner == plate.disk.outer {
            return self.rim(plate, 0);
        }
        for ring in 0..=plate.disk.loops {
            self.rim(plate, ring)?;
        }
        for slice in 0..plate.directions() {
            self.spoke(plate, slice)?;
        }
        Ok(())
    }

    /// 輪郭の円盤。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn edged_plate(&mut self, plate: Plate) -> Result<(), S::Stop> {
        if plate.disk.sweep < 360.0 {
            self.spoke(plate, 0)?;
            self.spoke(plate, plate.disk.slices)?;
        }
        self.rim(plate, 0)?;
        if plate.disk.inner == plate.disk.outer {
            return Ok(());
        }
        self.rim(plate, plate.disk.loops)
    }

    /// 円盤。法線は初めに一度だけ。
    ///
    /// # 契約
    /// - 拒む: 受け取る側が止めれば `Stop`
    pub(super) fn disk(&mut self, plate: Plate) -> Result<(), S::Stop> {
        let Quadric { normals, orientation, style, .. } = self.quadric;
        if normals != Normals::None {
            self.normal([0.0, 0.0, sign(orientation)])?;
        }
        match style {
            DrawStyle::Fill => self.solid_plate(plate),
            DrawStyle::Point => self.dotted_plate(plate),
            DrawStyle::Line => self.wire_plate(plate),
            DrawStyle::Silhouette => self.edged_plate(plate),
        }
    }
}
