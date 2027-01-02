//! Lock できる色の描く先の面の、CPU に見せる画素の窓。画素はふだん描く側にあり、Lock か GetDC をするときにゲストのメモリの窓へ
//! 写し、やめるときに窓から受け取る (guest/d3d9rtlock.golden)。

use sake_raster::drawing::Drawing;
use sake_raster::geom::Size;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_core::end::Broken;
use sake_winapi::step::Halt;

use super::super::blit::{load_vec, store};

/// CPU が面の画素に届く方法。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Opening {
    /// 単独の面としての方法は無い。テクスチャの段などは画素をゲストのメモリに置く。
    #[default]
    Shut,
    /// CreateDepthStencilSurface の Lock できる深度の形式。
    Depth,
    /// Lock できる色の描く先の面の窓の先頭。
    Window(Va),
}

/// 窓の形。1 画素 4 バイトの行を、8 の倍数のバイトごとに置く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// 一行の画素のバイト数。
    line: u32,
    /// 行の幅。
    pub pitch: u32,
    /// 行の数。
    rows: u32,
}

const fn broken(why: &'static str) -> Halt {
    Halt::Broken(Broken::State(why))
}

impl Frame {
    /// 大きさ `size` の面の窓。
    ///
    /// # 契約
    /// - 拒む: 全体のバイト数が 32 ビットに収まらなければ `None`
    /// - 後: 行の幅は 4 × 幅以上の一番小さい 8 の倍数 @test(tests::a_window_keeps_every_row)
    #[must_use]
    pub fn of(Size { width, height }: Size<u32>) -> Option<Frame> {
        let line = width.checked_mul(4)?;
        let pitch = line.checked_next_multiple_of(8)?;
        pitch.checked_mul(height)?;
        Some(Frame { line, pitch, rows: height })
    }

    /// 窓のバイト数。
    ///
    /// # 契約
    /// - 後: 行の幅 × 行の数 @test(tests::a_window_keeps_every_row)
    #[must_use]
    pub const fn bytes(self) -> u32 {
        self.pitch.saturating_mul(self.rows)
    }

    /// 行ごとの (詰めた並びの位置, 窓の番地)。
    fn lines(self, base: Va) -> impl Iterator<Item = Option<(usize, u32)>> {
        (0..self.rows).map(move |row| {
            let tight = sake_num::host_len(row.checked_mul(self.line)?);
            Some((tight, base.get().checked_add(row.checked_mul(self.pitch)?)?))
        })
    }

    /// 描く側の画素を貸して、窓 `base` に写す。
    ///
    /// # 契約
    /// - 拒む: 書けない窓か、面と合わない大きさなら止まる
    /// - 後: 窓の各行は面の行の画素で、面は画素を貸している @test(tests::a_window_keeps_every_row)
    /// - 失敗: 変えうる objects — 貸した後で止まる
    pub fn show(self, guest: &mut Guest<'_>, drawing: &mut Drawing, base: Va) -> Result<(), Halt> {
        let pixels = drawing.lend();
        for line in self.lines(base) {
            let (tight, at) = line.ok_or_else(|| broken("窓の行の番地"))?;
            let row = pixels.get(tight..).and_then(|rest| rest.get(..sake_num::host_len(self.line))).ok_or_else(|| broken("窓と面の大きさ"))?;
            store(guest, at, row)?;
        }
        Ok(())
    }

    /// 窓 `base` の画素を描く側へ返す。
    ///
    /// # 契約
    /// - 拒む: 読めない窓か、面と合わない大きさなら止まる
    /// - 後: 面の画素は窓の画素に、貸している間の塗りと描画を重ねたもの @test(tests::a_window_keeps_every_row)
    pub fn take(self, guest: &mut Guest<'_>, drawing: &mut Drawing, base: Va) -> Result<(), Halt> {
        let mut pixels = Vec::new();
        for line in self.lines(base) {
            let (_, at) = line.ok_or_else(|| broken("窓の行の番地"))?;
            pixels.extend(load_vec(guest, at, self.line)?);
        }
        if drawing.give_back(pixels) { Ok(()) } else { Err(broken("窓と面の大きさ")) }
    }
}
