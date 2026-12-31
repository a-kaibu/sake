//! EnumSurfaces が作れる面を挙げるときの形式と記述。

use super::*;
use sake_raster::geom::Size;
use sake::win::step::ended;

/// 列挙を始めたときに並べた面: 番地と作った順の番号 ([`crate::ddraw::Object::serial`])。
///
/// 呼び返しの中でゲストは面を手放し (参照が尽きれば消える)、同じ番地に新しいオブジェクトを作りうる。並べたときに
/// 確かめた「面がある」は、呼び返しが戻った後には信じられない。並べた面へは [`Listed::live`] で照らし直してからだけ
/// 届く (番地だけを取り出す口は無い)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Listed {
    pub(in crate::ddraw) at: u32,
    pub(in crate::ddraw) serial: u64,
}

impl Listed {
    /// 並べた面が今もあれば (同じ番地に同じ番号の面)、その番地。
    ///
    /// # 契約
    /// - 拒む: 番地のオブジェクトが無いか、番号が違うか (後から作った別のオブジェクト)、面でなければ `None`
    /// - 後: 並べた面の番地 @test(sake::guests ddenumref::the_default_host_matches_windows)
    pub(in crate::ddraw) fn live(self, ddraw: &Ddraw) -> Option<u32> {
        let object = ddraw.objects.get(&self.at)?;
        (object.serial == self.serial && matches!(object.kind, Kind::Surface(_))).then_some(self.at)
    }
}

/// 参照機の表示装置が持つ表示モードの数。RGB の形式を指定した「作れる面」の列挙は、形式の組をモードの数だけ繰り返す
/// (guest/ddsearch.golden の repeats)。
pub(in crate::ddraw) const FORMAT_ROUNDS: u32 = 219;

/// 「作れる面」の列挙が試す形式。
pub(in crate::ddraw) const TRIED: [PixelFormat; 4] = [
    PixelFormat { size: 0, flags: 0x60, four_cc: 0, bits: 8, masks: [0; 4] },
    PixelFormat { size: 0, flags: DDPF_RGB, four_cc: 0, bits: 16, masks: colors(Masks::RGB565, 0) },
    PixelFormat { size: 0, flags: DDPF_RGB, four_cc: 0, bits: 24, masks: colors(Masks::RGB888, 0) },
    PixelFormat { size: 0, flags: DDPF_RGB, four_cc: 0, bits: 32, masks: colors(Masks::RGB888, 0) },
];

/// 作れる面の列挙の残り: 大きさごとに、形式の並びを `rounds` 回ずつ試し、作れる組の記述を渡す。
///
/// 組は次に渡すときに作るので、呼び返しの間に持つのは位置だけになる。画面と協調レベルは、列挙を始めたときのものを使う。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Creatable {
    /// 指定した記述。
    pub(in crate::ddraw) asked: SurfaceDesc,
    /// 列挙する DirectDraw と、呼んだ版。
    pub(in crate::ddraw) this: u32,
    pub(in crate::ddraw) version: DrawVersion,
    /// 始めたときに、協調レベルが排他だったか。
    pub(in crate::ddraw) exclusive: bool,
    /// 始めたときの画面の大きさ。
    pub(in crate::ddraw) width: i32,
    pub(in crate::ddraw) height: i32,
    /// 次に試す大きさ ([`Creatable::sizes`] の位置)。
    pub(in crate::ddraw) size: usize,
    /// その大きさで、形式の並びを試し終えた回数。
    pub(in crate::ddraw) round: u32,
    /// 次に試す形式 ([`Creatable::formats`] の位置)。
    pub(in crate::ddraw) format: usize,
}

impl Creatable {
    /// 試す大きさ。大きさの無い記述は、主面のほかは表示モードの大きさを順に試す。
    pub(in crate::ddraw) const fn sizes(&self) -> &'static [(u32, u32, u32)] {
        let screen = self.asked.flags & DDSD_CAPS != 0 && self.asked.caps.caps & DDSCAPS_PRIMARYSURFACE != 0;
        if self.asked.flags & SIZED != 0 || screen { &[] } else { MODES }
    }

    /// 試す形式と回数。RGB の形式の記述だけが、その形式に代えて試す。
    pub(in crate::ddraw) const fn formats(&self) -> (&'static [PixelFormat], u32) {
        if self.asked.flags & DDSD_PIXELFORMAT != 0 && self.asked.format.flags & DDPF_RGB != 0 { (&TRIED, FORMAT_ROUNDS) } else { (&[], 1) }
    }

    /// 今の位置で試す記述。並びの終わりなら `None`。
    pub(in crate::ddraw) fn tried(&self) -> Option<SurfaceDesc> {
        let mut desc = self.asked;
        match self.sizes() {
            [] if self.size == 0 => {}
            sizes => {
                let (width, height, _) = sizes.get(self.size)?;
                desc = SurfaceDesc { flags: desc.flags | SIZED, width: *width, height: *height, ..desc };
            }
        }
        if let Some(format) = self.formats().0.get(self.format) {
            desc.format = PixelFormat { size: desc.format.size, ..*format };
        }
        Some(desc)
    }

    /// 位置を一つ進める。
    #[flux_rs::spec(fn(&mut Self))]
    pub(in crate::ddraw) const fn step(&mut self) {
        let (formats, rounds) = self.formats();
        self.format = self.format.saturating_add(1);
        if self.format < formats.len() {
            return;
        }
        self.format = 0;
        self.round = self.round.saturating_add(1);
        if self.round < rounds {
            return;
        }
        self.round = 0;
        self.size = self.size.saturating_add(1);
    }

    /// 次の記述。
    ///
    /// # 契約
    /// - 拒む: 残りが無ければ `None`。画面の大きさが面にできないか、大きすぎる面なら `End`
    /// - 後: 大きさごとに、形式の並びを順に `rounds` 回。形式の大きさの欄だけは指定のまま。CreateSurface の断る組は渡さない @test(sake::guests ddsearch::the_default_host_matches_windows) @test(sake::guests ddfound::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る組を過ぎた後で止まる
    #[flux_rs::spec(fn(&mut Self) -> Result<Option<Vec<u8>>, End>)]
    pub(in crate::ddraw) fn next(&mut self) -> Result<Option<Vec<u8>>, End> {
        while let Some(desc) = self.tried() {
            self.step();
            if let Some(offered) = self.offered(&desc)? {
                return Ok(Some(offered));
            }
        }
        Ok(None)
    }

    /// 記述 `desc` で作れる面の記述。
    ///
    /// # 契約
    /// - 拒む: 画面の大きさが面にできないか、大きすぎる面なら `End`
    /// - 後: CreateSurface の断る記述なら `None`。作れれば、作った面の記述。ビデオメモリの面の行の幅の欄は 0 で、テクスチャの段と、形式の大きさの欄があれば DDSD_FVF の旗は指定のまま @test(sake::guests ddsearch::the_default_host_matches_windows)
    pub(in crate::ddraw) fn offered(&self, desc: &SurfaceDesc) -> Result<Option<Vec<u8>>, End> {
        let Ok(plan) = plan(self.version, desc, self.exclusive) else { return Ok(None) };
        let plane = root_plane(Size { width: self.width, height: self.height }, &plan).map_err(|halt| ended("IDirectDraw7::EnumSurfaces", halt))?;
        let form: DescForm = self.version.surface().form();
        let made = Surface::new(Owner::borrowed(self.this), plan.traits(), plane, None, self.version.surface());
        // 実機: DDSURFACEDESC でも、深度の面を DDSURFACEDESC2 のように形式で述べる。
        let described = describe(&made, 0, DescForm::Second);
        let placed = plan.body != Body::Screen && !made.is(DDSCAPS_VIDEOMEMORY);
        let pitch = if placed { described.pitch } else { 0 };
        let kept = Kept { flags: desc.flags, format_size: desc.format.size }.searched();
        Ok(Some(SurfaceDesc { size: form.size(), flags: described.flags | kept, pitch, ..described }.bytes_of(form)))
    }
}
