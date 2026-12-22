//! 頂点を変換してバッファへ書く (IDirect3DDevice8::ProcessVertices)。
//!
//! 節: D3D8.PROCESS.PLACE (行列は WORLD・(VIEW・(PROJECTION・C)) を先に作る。C は切り取りの空間の -1 から 1 を 0 から 1 へ写す行列。
//! D3DRS_CLIPPING で、奥行が 0 から w の外なら割らずに書く)、D3D8.PROCESS.CARRY (元の頂点に在る値だけを書く)。

use super::color::byte;
use super::layout::{Layout, Raw};
use super::space::{Frames, Seat, Space};
use super::texgen::{Matrix, Seen, product, through};
use super::vertex::View;

/// 切り取りの空間を、左上が 0、右下が 1 の空間へ写す行列。
const HALVED: Matrix = [0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5, 0.5, 0.0, 1.0];
/// 画面の位置に足す値。
const NUDGE: f32 = 1e-6;

/// 頂点を変換するもの。
#[derive(Clone, Debug)]
pub(in crate::win) struct Process {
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
}

/// 色の割合の語 (D3DCOLOR)。
///
/// # 契約
/// - 後: 8 ビットへ丸めた値を、アルファ・赤・緑・青の順に上から並べた語 @test(sake::guests d3d8process::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (0 から 1 で止まる)
#[flux_rs::spec(fn([f32; _]) -> u32)]
fn packed([red, green, blue, alpha]: [f32; 4]) -> u32 {
    u32::from_le_bytes([blue, green, red, alpha].map(byte))
}

impl Process {
    /// 形 `layout` の頂点を `space` で変換するもの。
    ///
    /// # 契約
    /// - 後: 行列の積を先に作ったもの @test(sake::guests d3d8process::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(Layout, Space, View, bool, u32) -> Self)]
    pub(in crate::win) fn new(layout: Layout, space: Space, view: View, clips: bool, size: u32) -> Self {
        let last = product(&space.view, &product(&space.projection, &HALVED));
        let whole = space.worlds.iter().map(|world| product(world, &last)).collect();
        Process { layout, frames: space.frames(), whole, space, view, clips, size }
    }

    /// 頂点の画面の位置と、同次の座標の逆数。
    ///
    /// # 契約
    /// - 後: 冒頭の規則の四つ @test(sake::guests d3d8process::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも
    #[flux_rs::spec(fn(&Self, [f32; _]) -> [f32; _])]
    fn placed(&self, [u, v, z, w]: [f32; 4]) -> [f32; 4] {
        if self.clips && !(0.0 <= z && z <= w) {
            return [u, v, z, w];
        }
        let rhw = 1.0 / w;
        let [left, top, width, height] = [self.view.x, self.view.y, self.view.width, self.view.height].map(f32::from);
        let across = (u * rhw) * width + (left + NUDGE);
        let down = (v * rhw) * -height + ((top + height) + NUDGE);
        [across, down, (z * (self.view.far - self.view.near)) * rhw + self.view.near, rhw]
    }

    /// 頂点の語 `words` を変換して、形 `wanted` の頂点の語 `out` へ書く。`is_bare` なら位置と点の大きさだけを書く (D3DPV_DONOTCOPYDATA)。
    ///
    /// # 契約
    /// - 拒む: 元の語が足りなければ `None`
    /// - 後: 元に無い色と座標の所は変わらない @test(sake::guests d3d8process::the_default_host_matches_windows)
    /// - 変える: out
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[flux_rs::spec(fn(&Self, &[u32], Layout, bool, &mut [u32]) -> Option<()>)]
    pub(in crate::win) fn write(&self, words: &[u32], wanted: Layout, is_bare: bool, out: &mut [u32]) -> Option<()> {
        let raw = self.layout.read(words)?;
        let [x, y, z] = raw.place.map(f32::from_bits);
        let Seat { camera, normal, .. } = self.space.seat(&self.frames, [x, y, z], raw.weights, raw.normal.map(|normal| normal.map(f32::from_bits)));
        let spot = self.space.blended(raw.weights, self.whole.iter().map(|whole| through([x, y, z, 1.0], whole)));
        let [x, y, z, rhw] = self.placed(spot).map(f32::to_bits);
        let mut made = Raw { place: [x, y, z], rhw: Some(rhw), weights: &[], normal: None, size: Some(raw.size.unwrap_or(self.size)), diffuse: None, specular: None, sets: Vec::new() };
        if !is_bare {
            let own = (super::color::color(raw.diffuse.unwrap_or(u32::MAX)), super::color::color(raw.specular.unwrap_or(0)));
            let seen = Seen { place: camera, normal, local: self.space.local };
            (made.diffuse, made.specular) = (raw.diffuse, raw.specular);
            if let Some(light) = &self.space.light {
                let (diffuse, specular) = light.lit(&seen, own);
                (made.diffuse, made.specular) = (Some(packed(diffuse)), Some(packed(specular)));
            }
            if let Some(haze) = self.space.haze {
                let [ex, ey, ez, _] = camera;
                let [.., alpha] = packed([0.0, 0.0, 0.0, haze.clear(ez, (ex * ex + ey * ey + ez * ez).sqrt())]).to_le_bytes();
                let [blue, green, red, _] = made.specular.unwrap_or(0).to_le_bytes();
                made.specular = Some(u32::from_le_bytes([blue, green, red, alpha]));
            }
            made.sets = raw.sets;
        }
        wanted.put(&made, out);
        Some(())
    }
}
