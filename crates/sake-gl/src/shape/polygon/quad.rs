//! 複数の標本の面の線と点: Direct3D と同じく四角形にして塗る (guest/gl2msaa)。

use super::*;
use crate::number::narrow;

/// 複数の標本の面の線の幅 (画素)。glLineWidth の値によらない。
const LINE: f64 = 1.4;

impl Painter<'_> {
    /// 多角形の縁を滑らかにするか。複数の標本の面では標本で決まるので滑らかにしない。
    pub(in crate::shape) const fn is_softened(&self) -> bool {
        self.sample.is_none() && self.has(Cap::PolygonSmooth)
    }

    /// 端 `ends` を結ぶ線を、幅 1.4 画素の四角形にして塗る。
    ///
    /// # 契約
    /// - 後: 端はそのままで、線に直角な向きに幅の半分ずつ広げた四角形 @test(sake::guests gl2msaa::the_default_host_matches_windows)
    pub(in crate::shape) fn ribbon(&mut self, ends: [Corner; 2]) {
        let [from, to] = ends;
        let ([x0, y0], [x1, y1]) = (self.window.place(from.clip), self.window.place(to.clip));
        let (dx, dy) = (x1 - x0, y1 - y0);
        let length = (dx * dx + dy * dy).sqrt();
        if length == 0.0 {
            return;
        }
        let half = LINE / 2.0;
        let [across, up] = [-dy / length * half, dx / length * half];
        self.blot([moved(from, [across, up], self.window.size), moved(to, [across, up], self.window.size), moved(to, [-across, -up], self.window.size), moved(from, [-across, -up], self.window.size)]);
    }

    /// 点 `corner` を、一辺が点の大きさの四角形にして塗る。奥行きに `lift` を足す。
    ///
    /// # 契約
    /// - 後: 中心が点の所の四角形 @test(sake::guests gl2msaa::the_default_host_matches_windows)
    pub(in crate::shape) fn square(&mut self, corner: &Corner, lift: f32) {
        let half = f64::from(self.groups.point_size) / 2.0;
        let size = self.window.size;
        let mut corners = [[-half, -half], [half, -half], [half, half], [-half, half]].map(|by| moved(*corner, by, size));
        for to in &mut corners {
            let [x, y, z, w] = to.clip;
            to.clip = [x, y, narrow(f64::from(lift) * f64::from(w) + f64::from(z)), w];
        }
        self.blot(corners);
    }

    /// 四角形 `corners` を、多角形の模様を掛けずに塗る。
    fn blot(&mut self, corners: [Corner; 4]) {
        let held = self.patterned;
        self.patterned = false;
        self.fill(&corners);
        self.patterned = held;
    }
}

/// 窓の大きさ `size` で、窓の座標を `by` 画素動かした角。
fn moved(corner: Corner, [across, up]: [f64; 2], [width, height]: [f64; 2]) -> Corner {
    let [x, y, z, w] = corner.clip;
    let shifted = |at: f32, by: f64, span: f64| narrow(f64::from(at) + by * 2.0 / span * f64::from(w));
    Corner { clip: [shifted(x, across, width), shifted(y, up, height), z, w], ..corner }
}
