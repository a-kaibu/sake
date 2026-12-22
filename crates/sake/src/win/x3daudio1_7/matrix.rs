//! 音量を話者へ振り分ける行列。

use sake_cpu::f80::Function;

use crate::win::ctx::DllState;
use crate::win::float::{Raised, Single};
use crate::win::float::x87::HugeAngle;

use super::build::{Build, HALF, dot};
use super::calculate::ZERO_CENTER;
use super::layout::{EPSILON, PI, QUARTER, Speakers, TURN, row, sides, speakers, spread_rows, spreads};
use super::scene::{Emitter, Handle, Listener, Settings, Vector, cross, minus};
use super::work::{Step, Work};

/// 均して鳴らし始める距離の下限 (3 × FLT_EPSILON)。
const NEAR: u32 = 0x34C0_0000;

/// 行列の列一つの計算の間、変わらないもの。
#[derive(Clone, Copy, Debug)]
struct Column<'a> {
    /// 話者の配置。
    handle: &'a Handle,
    /// 行列の置き場。
    settings: &'a Settings,
    /// 列の番号。
    channel: u32,
    /// 正面の中央の話者を使わない。
    centerless: bool,
}

/// 音源の位置から見た、軸 `top` の周りに角の余弦 `cos` と正弦 `sin` だけ回した腕 `arm` の先の位置。
///
/// # 契約
/// - 後: `position` に回した腕を足した位置。積と和の順は DLL の作りごとに実機のもの @test(sake::guests x3dscene::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Build, Vector, (Single, Single), Vector, Vector) -> Vector)]
fn turned(build: Build, [ux, uy, uz]: Vector, (cos, sin): (Single, Single), [rx, ry, rz]: Vector, [px, py, pz]: Vector) -> Vector {
    let rest = cos.like(crate::win::float::ONE) - cos;
    let (across_x, across_y, across_z) = (ux * sin, uy * sin, uz * sin);
    match build {
        Build::X87 => {
            let (xy, xz, yz) = (uy * ux * rest, ux * uz * rest, uy * uz * rest);
            let (xx, yy, zz) = (ux * ux * rest + cos, uy * uy * rest + cos, uz * uz * rest + cos);
            [
                xx * rx + (xy - across_z) * ry + (across_y + xz) * rz + px,
                yy * ry + (yz - across_x) * rz + (across_z + xy) * rx + py,
                zz * rz + (across_x + yz) * ry + (xz - across_y) * rx + pz,
            ]
        }
        Build::Sse2 => {
            let (part_x, part_y, part_z) = (ux * rest, uy * rest, uz * rest);
            let (xy, xz, yz) = (uy * part_x, part_x * uz, part_y * uz);
            let (xx, yy, zz) = (ux * part_x + cos, part_y * uy + cos, part_z * uz + cos);
            [
                xx * rx + (xy - across_z) * ry + (across_y + xz) * rz + px,
                yy * ry + (across_z + xy) * rx + (yz - across_x) * rz + py,
                (across_x + yz) * ry + (xz - across_y) * rx + zz * rz + pz,
            ]
        }
    }
}

/// 聴き手から見た音の位置。
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// 水平面での距離。
    flat: Single,
    /// 水平面での方位。
    azimuth: Single,
    /// 内側の半径を高さで広げた境まで、距離が足りない割合の傾き。境の外なら `None`。
    overlap: Option<Single>,
}

impl<D: DllState> Work<'_, '_, '_, D> {
    /// 向き `[right, up, front]` の聴き手から見た、位置の差 `v` の音。
    ///
    /// # 契約
    /// - 拒む: 範囲の外の角なら [`HugeAngle`]
    /// - 後: 水平面での距離が 0 とみなせれば `None`。他は距離と方位と、内側の半径との重なり @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 旗を集めた後で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, Vector, [Vector; 3], (Single, Single)) -> Result<Option<Seen>, HugeAngle>)]
    fn see(&mut self, v: Vector, [right, up, front]: [Vector; 3], (radius, angle): (Single, Single)) -> Result<Option<Seen>, HugeAngle> {
        let least = self.floats.single(EPSILON);
        let quarter = self.floats.single(QUARTER);
        match self.build {
            Build::X87 => {
                let ([rx, ry, rz], [ux, uy, uz], [fx, fy, fz]) = (right, up, front);
                let [x, y, z] = v.map(Single::wide);
                let beside = rz.wide() * z + ry.wide() * y + rx.wide() * x;
                let ahead = z * fz.wide() + y * fy.wide() + x * fx.wide();
                let [x, y, z] = v;
                let height = uz * z + uy * y + ux * x;
                let flat = (ahead * ahead + beside * beside).root();
                let (order, raised) = least.wide().order(flat);
                self.note(raised);
                if matches!(order, Some(core::cmp::Ordering::Greater | core::cmp::Ordering::Equal)) {
                    return Ok(None);
                }
                let azimuth = beside.angle_from(ahead).single();
                let sine = angle.wide().trig(Function::Sin)?;
                let reach = sine.single() * height + radius;
                let near = flat.single();
                let overlap = if self.reaches(near, reach) {
                    None
                } else {
                    let reach = sine * height + radius;
                    Some(((reach - flat) * quarter / (reach + reach)).trig(Function::Tan)?.single())
                };
                Ok(Some(Seen { flat: near, azimuth, overlap }))
            }
            Build::Sse2 => {
                let [beside, height, ahead] = [right, up, front].map(|axis| dot(v, axis));
                let flat = (ahead * ahead + beside * beside).double().root().single();
                if self.reaches(least, flat) {
                    return Ok(None);
                }
                let azimuth = beside.double().angle_from(ahead.double()).returned();
                let reach = self.build.trig(angle, Function::Sin)? * height + radius;
                let overlap = if self.reaches(flat, reach) {
                    None
                } else {
                    Some(self.build.trig((reach - flat) * quarter / (reach + reach), Function::Tan)?)
                };
                Ok(Some(Seen { flat, azimuth, overlap }))
            }
        }
    }

    /// 方位 `azimuth` から来る大きさ `gain` の音を、両側の話者の欄へ足す。
    ///
    /// # 契約
    /// - 拒む: 行列に触れられなければ access violation
    /// - 後: 二つの話者の欄に、足すと `gain` になる音量を足した。話者にぴったり重なれば片方だけに足す @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 左の欄に足した後で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, &Column, Single, Single) -> Step<()>)]
    fn distribute(&mut self, column: &Column<'_>, gain: Single, azimuth: Single) -> Step<()> {
        let Column { handle, settings, channel, centerless } = *column;
        let around = match speakers(handle.mask, centerless) {
            Speakers::Center => return self.add(settings.cell(0, channel), gain),
            Speakers::Around(around) => around,
        };
        let (sides, raised) = sides(self.floats, around, azimuth);
        self.note(raised);
        let place = |index: u32| settings.cell(row(index, handle.mask, centerless, handle.lfe != u32::MAX), channel);
        let ((left, to_left), (right, to_right)) = (sides.left, sides.right);
        let least = self.floats.single(EPSILON);
        if self.above(least, to_left) {
            return self.add(place(left), gain);
        }
        if self.above(least, to_right) {
            return self.add(place(right), gain);
        }
        let slope = self.build.slope(to_left, to_right)?;
        let part = gain / (slope + self.floats.one());
        self.add(place(left), part)?;
        self.add(place(right), slope * part)
    }

    /// 曲線の音量の在る行列の一行目を、話者へ振り分ける。
    ///
    /// # 契約
    /// - 拒む: 方位か行列に触れられなければ access violation。範囲の外の角なら `Stop::Angle`
    /// - 後: 低音でないチャンネルの列が、聴き手から見た方位の話者へ振り分けた音量になる @test(sake::guests x3dplace::the_default_host_matches_windows) @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の列を書いた後で止まる
    ///
    /// 篩型で絞らない: 旗と番地はどの値でも (触れられなければ access violation)
    #[flux_rs::spec(fn(&mut Self, &Handle, &Listener, &Emitter, &Settings, u32) -> Step<()>)]
    pub(super) fn matrix(&mut self, handle: &Handle, listener: &Listener, emitter: &Emitter, settings: &Settings, flags: u32) -> Step<()> {
        let right = cross(listener.top, listener.front);
        let axes = [right, cross(listener.front, right), listener.front];
        let arm = emitter.front.map(|side| side * emitter.radius);
        for channel in 0..emitter.channels {
            let mut position = emitter.position;
            if emitter.channels > 1 {
                let azimuth = self.value(emitter.azimuths.wrapping_add(channel.wrapping_mul(4)))?;
                if self.equals(azimuth, azimuth.like(TURN)) {
                    continue;
                }
                let turn = (self.build.trig(azimuth, Function::Cos)?, self.build.trig(azimuth, Function::Sin)?);
                position = turned(self.build, emitter.top, turn, arm, position);
            }
            let column = Column { handle, settings, channel, centerless: flags & ZERO_CENTER != 0 };
            self.place(&column, minus(position, listener.position), axes, emitter.inner)?;
        }
        Ok(())
    }

    /// 列 `column` の音量を、聴き手から見て `v` にある音として振り分ける。
    ///
    /// # 契約
    /// - 拒む: 行列に触れられなければ access violation。範囲の外の角なら `Stop::Angle`
    /// - 後: 真上と真下は全ての話者に均して、内側の半径の中は反対側にも分けて、他は両側の話者へ振り分けた @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の行を書いた後で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, &Column, Vector, [Vector; 3], (Single, Single)) -> Step<()>)]
    fn place(&mut self, column: &Column<'_>, v: Vector, axes: [Vector; 3], inner: (Single, Single)) -> Step<()> {
        let settings = column.settings;
        let top = settings.cell(0, column.channel);
        let gain = self.value(top)?;
        self.write(top, self.floats.zero())?;
        let Some(Seen { flat, azimuth, overlap }) = self.see(v, axes, inner)? else {
            let even = self.even(column, gain);
            for row in (0..settings.to).filter(|row| spreads(column.handle.lfe, column.centerless, *row)) {
                self.write(settings.cell(row, column.channel), even)?;
            }
            return Ok(());
        };
        let Some(slope) = overlap else { return self.settle_near(column, gain, gain, (flat, azimuth), inner.0) };
        let part = gain / (slope + self.floats.one());
        self.distribute(column, part, azimuth)?;
        self.settle_near(column, part * slope, gain, (flat, azimuth + azimuth.like(PI)), inner.0)
    }

    /// 列 `column` の音 `gain` を、振り分ける話者の数で割った値。行が無くても、割り算の旗を集める。
    ///
    /// # 契約
    /// - 後: 単精度へ丸めた商。x87 の作りは登録の上で割る @test(sake::guests x3dscene::the_default_host_matches_windows)
    /// - 変える: self.seen
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, &Column, Single) -> Single)]
    fn even(&mut self, column: &Column<'_>, gain: Single) -> Single {
        let rows = spread_rows(column.settings.to, column.handle.lfe, column.centerless);
        let even = match self.build {
            Build::X87 => (gain.wide() / self.floats.integer(rows)).single(),
            Build::Sse2 => gain / self.floats.count(rows),
        };
        self.note(Raised::of(&[even]));
        even
    }

    /// 大きさ `gain` の音を方位 `azimuth` へ振り分け、内側の半径 `radius` の半分より近ければ、列の音 `whole` を均した音量へ寄せる。
    ///
    /// # 契約
    /// - 拒む: 行列に触れられなければ access violation
    /// - 後: 列に音を足し、近ければ距離 `flat` の割合で均した音量との間にした @test(sake::guests x3dplace::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 前の行を書いた後で止まる
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, &Column, Single, Single, (Single, Single), Single) -> Step<()>)]
    fn settle_near(&mut self, column: &Column<'_>, gain: Single, whole: Single, (flat, azimuth): (Single, Single), radius: Single) -> Step<()> {
        self.distribute(column, gain, azimuth)?;
        let half = flat.like(NEAR).max(radius * flat.like(HALF));
        if !self.reaches(half, flat) {
            return Ok(());
        }
        let even = self.even(column, whole);
        let share = (flat - flat.like(EPSILON)) / half;
        self.note(Raised::of(&[share]));
        let settings = column.settings;
        for row in (0..settings.to).filter(|row| spreads(column.handle.lfe, column.centerless, *row)) {
            let at = settings.cell(row, column.channel);
            let placed = share * self.value(at)?;
            self.write(at, (self.floats.one() - share) * even + placed)?;
        }
        Ok(())
    }
}
