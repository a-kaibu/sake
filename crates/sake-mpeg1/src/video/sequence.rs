//! シーケンスヘッダー。

use sake_save::Save;
use crate::Broken;
use crate::bits::Bits;
use crate::block::Matrices;
use crate::frame::Size;

/// 1 秒に見せる絵の数: `seconds` 秒に `frames` 枚。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Rate {
    /// 絵の数。
    #[save(1)]
    pub frames: u32,
    /// 秒の数。
    #[save(2)]
    pub seconds: u32,
}

/// 並びの頭 (シーケンスヘッダ) の内容。
#[derive(Clone, Debug, Save)]
pub struct Sequence {
    /// 絵の大きさ。
    #[save(1)]
    pub size: Size,
    /// 絵の速さ。
    #[save(2)]
    pub rate: Rate,
    /// 絵の速さの符号 (1〜8)。
    #[save(3)]
    pub rate_code: u32,
    /// 画素の縦と横の比の符号。1 は正方形。
    #[save(4)]
    pub shape: u32,
    /// 1 秒のビット数 (400 ビットを 1 とする)。
    #[save(5)]
    pub bit_rate: u32,
    /// 開始符号を含む、ヘッダのバイトの並び。
    #[save(6)]
    pub header: Vec<u8>,
    #[save(7)]
    pub(super) matrices: Matrices,
}

/// 絵の速さの符号 (2.4.3.2 節の表) の速さ。
pub(super) const RATES: [Rate; 8] = [
    Rate { frames: 24000, seconds: 1001 },
    Rate { frames: 24, seconds: 1 },
    Rate { frames: 25, seconds: 1 },
    Rate { frames: 30000, seconds: 1001 },
    Rate { frames: 30, seconds: 1 },
    Rate { frames: 50, seconds: 1 },
    Rate { frames: 60000, seconds: 1001 },
    Rate { frames: 60, seconds: 1 },
];

impl Sequence {
    /// シーケンスヘッダ (開始符号の後から) を読む。
    ///
    /// # 契約
    /// - 拒む: 途中で終われば [`Broken::Cut`]、大きさ・速さの符号・量子化の行列が仕様の外なら [`Broken::Header`]
    /// - 後: 大きさ・速さ・量子化の行列 @test(a_stream_decodes_to_the_measured_pictures)
    pub(super) fn read(data: &[u8]) -> Result<Sequence, Broken> {
        let mut bits = Bits::new(data);
        let width = bits.take(12)?;
        let height = bits.take(12)?;
        let shape = bits.take(4)?;
        let code = bits.take(4)?;
        let bit_rate = bits.take(18)?;
        // 印・仮の入れ物の大きさ・制約の印。
        bits.skip(12)?;
        let size = Size::of(width, height).ok_or(Broken::Header)?;
        let rate = usize::try_from(code).ok().and_then(|code| RATES.get(code.checked_sub(1)?)).ok_or(Broken::Header)?;
        let matrices = Matrices::read(&mut bits)?;
        // ヘッダはバイトの境で終わる (印を含めて 64 ビットと、書かれた行列の 512 ビットずつ)。
        let read = data.len().checked_sub(bits.whole_bytes_left()).ok_or(Broken::Cut)?;
        let header = [&[0, 0, 1, 0xb3], data.get(..read).ok_or(Broken::Cut)?].concat();
        Ok(Sequence { size, rate: *rate, rate_code: code, shape, bit_rate, header, matrices })
    }
}
