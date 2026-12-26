//! 頂点を変換してバッファへ書く (IDirect3DDevice8::ProcessVertices)。
//!
//! 節: D3D8.PROCESS.PLACE (行列は WORLD・(VIEW・(PROJECTION・C)) を先に作る。C は切り取りの空間の -1 から 1 を 0 から 1 へ写す行列。
//! D3DRS_CLIPPING で、奥行が 0 から w の外か切り取りの面の外なら割らずに書く)、D3D8.PROCESS.CARRY (元の頂点に在る値と計算した値だけを書く)、
//! D3D8.PROCESS.ORDER (全ての頂点の位置を書いた後に、頂点の順に色と座標を書く。行き先の形に無い計算した値と、行き先の組に収まらない座標は、後ろの
//! 語へはみ出す)、D3D8.PROCESS.FOG (霧の割合は、行き先の反射の色の所の一番上のバイト)。

use sake_num::{Absent, OrAbsent as _};
use super::color::{byte, color};
use super::layout::Layout;
use super::space::{Frames, Seat, Space};
use super::texgen::flow::Course;
use super::texgen::{Coordinates, Matrix, Seen, product, solved, through};
use super::vertex::View;
use sake_mem::guest::host_len;

/// 切り取りの空間を、左上が 0、右下が 1 の空間へ写す行列。
const HALVED: Matrix = [0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5, 0.5, 0.0, 1.0];
/// 画面の位置に足す値。
const NUDGE: f32 = 1e-6;

/// 頂点を変換するもの。
#[derive(Clone, Debug)]
pub struct Process {
    /// 頂点の形。
    layout: Layout,
    /// 空間。
    space: Space,
    /// 行列の積。
    frames: Frames,
    /// WORLD ごとの、左上が 0 の空間までの積。
    whole: Vec<Matrix>,
    /// ビューポート。
    view: View,
    /// 奥行の外の頂点を割らないか (D3DRS_CLIPPING)。
    clips: bool,
    /// 大きさの無い頂点の点の大きさ (D3DRS_POINTSIZE の語)。
    size: u32,
    /// 切り取りの面の、切り取りの空間の係数。
    planes: Vec<[f32; 4]>,
    /// 座標の並び。
    flow: Course,
}

/// 左上が 0 の切り取りの空間の位置 `spot` の、変換した位置。`clips` で奥行の外か面の外なら、割らずにそのまま返す。
///
/// # 契約
/// - 後: 冒頭の規則の四つ @test(sake::guests d3d8process::the_default_host_matches_windows) @test(sake::guests d3d8vs::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置はどの値でも
fn placed(view: View, clips: bool, planes: &[[f32; 4]], [u, v, z, w]: [f32; 4]) -> [f32; 4] {
    let is_cut = |[a, b, c, d]: &[f32; 4]| a * u + b * v + c * z + d * w < 0.0;
    if clips && (!(0.0 <= z && z <= w) || planes.iter().any(is_cut)) {
        return [u, v, z, w];
    }
    let rhw = 1.0 / w;
    let [left, top, width, height] = [view.x, view.y, view.width, view.height].map(f32::from);
    let across = (u * rhw) * width + (left + NUDGE);
    let down = (v * rhw) * -height + ((top + height) + NUDGE);
    [across, down, (z * (view.far - view.near)) * rhw + view.near, rhw]
}

/// 頂点シェーダーの出力。書いていない物は `None`。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shaded {
    /// oPos (クリップ空間)。
    pub position: [f32; 4],
    /// oPts の x。
    pub size: Option<f32>,
    /// oD0。
    pub diffuse: Option<[f32; 4]>,
    /// oD1。
    pub specular: Option<[f32; 4]>,
    /// oFog の x。
    pub fog: Option<f32>,
    /// oT# の書いた数 (x から順に何成分か) と値。
    pub coordinates: [Option<(u32, [f32; 4])>; 8],
}

impl Layout {
    /// 頂点シェーダーが座標の組を `counts` のとおりに書く出力の、行き先になれるか。
    ///
    /// # 契約
    /// - 後: 変換した位置の形で、書く組を全て同じ数で持てば真 @test(sake::guests d3d8vsout::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの値でも (比べるだけ)
    #[must_use]
    pub fn takes_shaded(self, counts: &[Option<u32>; 8]) -> bool {
        self.is_placed() && (0..).zip(counts).all(|(set, count)| count.is_none_or(|count| set < self.sets && self.count(set) == count))
    }

    /// 色と反射の色の所を持つか。
    ///
    /// # 契約
    /// - 後: 形の印 @test(sake::guests d3d8vsout::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    pub const fn colored(self) -> [bool; 2] {
        let (_, diffuse, specular) = self.holdings();
        [diffuse, specular]
    }

    /// 頂点シェーダーの出力 `made` を、形 `self` の頂点の語 `room` へ書く。`view` は今のビューポート、`clips` は D3DRS_CLIPPING。書いていない所は
    /// 変えない。
    ///
    /// # 契約
    /// - 前: [`Layout::takes_shaded`] が真 @caller
    /// - 後: 変換した位置と、書いた出力のうち形にある所。反射の色の語は oD1 の色と oFog の不透明度で、片方だけなら他は 0 @test(sake::guests d3d8vsout::the_default_host_matches_windows)
    /// - 変える: room
    ///
    /// 篩型で絞らない: どの値でも
    pub fn write_shaded(self, made: &Shaded, view: View, clips: bool, room: &mut [u32]) {
        let [x, y, z, w] = made.position;
        let spot = [x.midpoint(w), y.midpoint(w), z, w];
        let [across, down, depth, rhw] = placed(view, clips, &[], spot);
        // 画面の位置が保護帯の外 (非数を含む) なら、割らずにそのまま返す。
        let is_guarded = [across, down].iter().all(|at| (-GUARD_BAND..=GUARD_BAND).contains(at));
        for (to, value) in room.iter_mut().zip(if !clips || is_guarded { [across, down, depth, rhw] } else { spot }) {
            *to = value.to_bits();
        }
        let (at, (has_size, has_diffuse, has_specular)) = (self.places(), self.holdings());
        set(room, at.size, made.size.filter(|_| has_size).map(f32::to_bits));
        set(room, at.diffuse, made.diffuse.filter(|_| has_diffuse).map(packed));
        let gleam = (made.specular.is_some() || made.fog.is_some()).then(|| {
            let [red, green, blue, _] = made.specular.absent_default(Absent::Omitted);
            packed([red, green, blue, made.fog.absent(Absent::Omitted, 0.0)])
        });
        set(room, at.specular, gleam.filter(|_| has_specular));
        let mut start = at.sets;
        for (set, coordinate) in (0..self.sets).zip(&made.coordinates) {
            let count = host_len(self.count(set));
            if let Some((written, value)) = coordinate {
                for (to, value) in room.iter_mut().skip(start).zip(value).take(host_len(*written)) {
                    *to = value.to_bits();
                }
            }
            start = start.saturating_add(count);
        }
    }
}

/// D3DCAPS8 の GuardBandLeft から GuardBandBottom の大きさ。
const GUARD_BAND: f32 = 1.0e8;

/// 色の割合の語 (D3DCOLOR)。
///
/// # 契約
/// - 後: 8 ビットへ丸めた値を、アルファ・赤・緑・青の順に上から並べた語 @test(sake::guests d3d8process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (0 から 1 で止まる)
fn packed([red, green, blue, alpha]: [f32; 4]) -> u32 {
    u32::from_le_bytes([blue, green, red, alpha].map(byte))
}

impl Process {
    /// 形 `layout` の頂点を、`space` と段の座標の作り方 `stages` で変換するもの。
    ///
    /// # 契約
    /// - 後: 行列の積と座標の並びを先に作ったもの @test(sake::guests d3d8process::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (覚えるだけ)
    #[must_use]
    pub fn new(layout: Layout, (space, stages): (Space, &[Coordinates]), view: View, clips: bool, size: u32) -> Self {
        let last = product(&space.view, &product(&space.projection, &HALVED));
        let whole = space.worlds.iter().map(|world| product(world, &last)).collect();
        let planes = space.planes.iter().map(|plane| solved(&last, *plane)).collect();
        Process { layout, frames: space.frames(), whole, view, clips, size, planes, flow: Course::of(stages, layout), space }
    }

    /// 形 `wanted` の頂点へ書けるか。
    ///
    /// # 契約
    /// - 後: 変換した位置で、座標の並びが収まり、混ぜる行列に足りる重みが元の頂点にあれば真 @test(sake::guests d3d8process::the_default_host_matches_windows)
    #[must_use]
    pub fn fits(&self, wanted: Layout) -> bool {
        let weighed = self.layout.is_placed() || self.space.worlds.len() <= host_len(self.layout.weights()).saturating_add(1);
        wanted.is_placed() && weighed && self.flow.fits(self.layout, wanted)
    }

    /// 頂点の画面の位置と、同次の座標の逆数。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の四つ @test(sake::guests d3d8process::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    fn placed(&self, spot: [f32; 4]) -> [f32; 4] {
        placed(self.view, self.clips, &self.planes, spot)
    }

    /// 頂点の語の並び `vertices` (一つの頂点の後ろにも、続く語を持つ) を変換して、形 `wanted` の頂点の語の並び `out` へ書く。`is_bare` なら
    /// 位置と点の大きさだけを書く (D3DPV_DONOTCOPYDATA)。
    ///
    /// # 契約
    /// - 拒む: 元の語が足りなければ `None`
    /// - 後: 計算しない、元に無い色と座標の所は変わらない @test(sake::guests d3d8process::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 変えうる out — 足りない頂点の前まで書く
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(&Self, &[Vec<u32>], Layout, bool, &mut [u32]) -> Option<()>)]
    pub fn write(&self, vertices: &[Vec<u32>], wanted: Layout, is_bare: bool, out: &mut [u32]) -> Option<()> {
        let stride = host_len(wanted.bytes() / 4);
        for (words, room) in vertices.iter().zip(out.chunks_mut(stride)) {
            self.place(words, wanted, is_bare, room)?;
        }
        if is_bare {
            return Some(());
        }
        for (index, words) in vertices.iter().enumerate() {
            self.dress(words, wanted, out.get_mut(index.saturating_mul(stride)..)?)?;
        }
        Some(())
    }

    /// 頂点の語 `words` の、変換した位置と点の大きさと、`is_bare` でなければ写すだけの色を `room` へ書く。
    ///
    /// # 契約
    /// - 拒む: 元の語が足りなければ `None`
    /// - 後: 位置と同次の座標の逆数。大きさの所があれば、元の大きさか D3DRS_POINTSIZE。計算しない色は、元と行き先の両方の形に在るときだけ写す @test(sake::guests d3d8process::the_default_host_matches_windows)
    /// - 変える: room
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(&Self, &[u32], Layout, bool, &mut [u32]) -> Option<()>)]
    fn place(&self, words: &[u32], wanted: Layout, is_bare: bool, room: &mut [u32]) -> Option<()> {
        let raw = self.layout.read(words)?;
        let [x, y, z] = raw.place.map(f32::from_bits);
        let spot = self.space.blended(raw.weights, self.whole.iter().map(|whole| through([x, y, z, 1.0], whole)));
        for (to, value) in room.iter_mut().zip(self.placed(spot)) {
            *to = value.to_bits();
        }
        let (at, (has_size, has_diffuse, has_specular)) = (wanted.places(), wanted.holdings());
        set(room, at.size, raw.size.or(Some(self.size)).filter(|_| has_size));
        set(room, at.diffuse, raw.diffuse.filter(|_| has_diffuse && !is_bare && self.space.light.is_none()));
        set(room, at.specular, raw.specular.filter(|_| has_specular && !is_bare && !self.shines()));
        Some(())
    }

    /// 反射の色を計算するか。
    ///
    /// # 契約
    /// - 後: 光があり、D3DRS_SPECULARENABLE なら真 @test(sake::guests d3d8process::the_default_host_matches_windows)
    fn shines(&self) -> bool {
        self.space.light.as_ref().is_some_and(|light| light.shines)
    }

    /// 頂点の語 `words` の計算する色と座標を、その頂点から後ろの語 `room` へ書く。
    ///
    /// # 契約
    /// - 拒む: 元の語が足りなければ `None`
    /// - 後: 色、反射の色、霧の割合、座標の順に書く @test(sake::guests d3d8process::the_default_host_matches_windows)
    /// - 変える: room
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(&Self, &[u32], Layout, &mut [u32]) -> Option<()>)]
    fn dress(&self, words: &[u32], wanted: Layout, room: &mut [u32]) -> Option<()> {
        let raw = self.layout.read(words)?;
        let tail = words.get(if raw.sets.is_empty() { 0 } else { self.layout.places().sets }..)?;
        let Seat { camera, normal, .. } = self.space.seat(&self.frames, raw.place.map(f32::from_bits), raw.weights, raw.normal.map(|normal| normal.map(f32::from_bits)));
        let seen = Seen { place: camera, normal, local: self.space.local };
        let (at, (_, _, has_specular)) = (wanted.places(), wanted.holdings());
        if let Some(light) = &self.space.light {
            let (diffuse, specular) = light.lit(&seen, (color(raw.diffuse.absent(Absent::Omitted, u32::MAX)), color(raw.specular.absent(Absent::Omitted, 0))));
            set(room, at.diffuse, Some(packed(diffuse)));
            // 行き先に反射の色が無くても、黒でない色は書く。変換した位置の頂点は、元と行き先の両方にあるときだけ書く。
            let is_wanted = |gleam: &u32| if has_specular { !(self.layout.is_placed() && raw.specular.is_none()) } else { gleam & 0xFF_FFFF != 0 };
            set(room, at.specular, Some(packed(specular)).filter(|gleam| light.shines && is_wanted(gleam)));
        }
        if let Some(haze) = self.space.haze {
            let [ex, ey, ez, _] = camera;
            let clear = |z: f32, far: f32| byte(haze.clear(z, far));
            if self.layout.is_placed() && raw.specular.is_none() {
                // 変換した位置の頂点の霧は、カメラの所の割合になる。
                if has_specular {
                    crown(room, at.specular, clear(0.0, 0.0));
                }
            } else {
                if has_specular && raw.specular.is_none() && !self.shines() {
                    set(room, at.specular, Some(0));
                }
                crown(room, at.specular, clear(ez, (ex * ex + ey * ey + ez * ez).sqrt()));
            }
        }
        for (to, word) in room.iter_mut().skip(at.sets).zip(self.flow.words(&raw.sets, tail, &seen)) {
            *to = word;
        }
        Some(())
    }
}

/// 語の並び `room` の `at` 番に `value` を書く。
///
/// # 契約
/// - 後: 値が無いか、並びの外なら何もしない @test(sake::guests d3d8process::the_default_host_matches_windows)
/// - 変える: room
///
/// 篩型で絞らない: 番号はどの値でも (外なら何もしない)
#[flux_rs::spec(fn(&mut [u32], usize, Option<u32>))]
fn set(room: &mut [u32], at: usize, value: Option<u32>) {
    if let (Some(to), Some(value)) = (room.get_mut(at), value) {
        *to = value;
    }
}

/// 語の並び `room` の `at` 番の、一番上のバイトを `share` にする。
///
/// # 契約
/// - 後: 下の 24 ビットは変わらない。並びの外なら何もしない @test(sake::guests d3d8process::the_default_host_matches_windows)
/// - 変える: room
///
/// 篩型で絞らない: 番号はどの値でも (外なら何もしない)
#[flux_rs::spec(fn(&mut [u32], usize, u8))]
fn crown(room: &mut [u32], at: usize, share: u8) {
    if let Some(to) = room.get_mut(at) {
        let [blue, green, red, _] = to.to_le_bytes();
        *to = u32::from_le_bytes([blue, green, red, share]);
    }
}
