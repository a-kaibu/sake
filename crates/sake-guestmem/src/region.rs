//! ゲストのメモリの内容を置く一続きの領域。
//!
//! ゲストの全ての実体は、一つの領域の中の重ならない位置に置く (位置は kome の `LinearLayout` が
//! 決める)。翻訳したブロックの速い経路は、ゲストの番地をこの領域の中の位置へ写して直に読み書き
//! する。そのため領域は、ブロックが読み書きできる記憶の中に置かなければならない。どこに置くかは
//! 実行器が決める ([`RegionSource::region`]):
//!
//! - 参照実行器は [`VecRegion`] (sake 自身のメモリの中)。参照実行器はブロックを持たないので、領域は
//!   バイトの置き場 ([`Region`]) であればよく、ブロックの記憶の中の番地 ([`BlockRegion::base`]) を求めない。
//! - V8 の実行器は [`LinearRegion`] (sake 自身のメモリの中。V8 のブロックは sake_node.wasm の線形メモリを
//!   import するので、そのまま読み書きできる)。
//! - wasmi の実行器は自分の Store の中の Wasm の記憶。
//!
//! ```compile_fail
//! // 参照実行器の領域は、ブロックの記憶の中の番地を持たない。
//! fn blocks<R: sake_guestmem::region::BlockRegion>() {}
//! blocks::<sake_guestmem::region::VecRegion>();
//! ```
//!
//! 領域が伸びると中身の番地が動くことがある。ブロックは呼ばれるたびに、状態の記憶の
//! sake-wasm の `abi::REGION_BASE` から先頭の番地を読むので、呼び出しの間で動いても構わない。呼び出しの
//! 間 (ブロックの実行中) には伸ばさない。

use core::ops::Range;
use sake_num::Clamped;

/// 領域を伸ばせなかった (ホストのメモリが足りない、または上限を越える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RegionFull;

/// ゲストのメモリの内容を置く一続きの領域。位置は先頭からのバイト数。
pub trait Region {
    /// 長さを `len` 以上にする。増えた部分は 0。
    ///
    /// # Errors
    ///
    /// 伸ばせない。長さも中身も変えない。
    ///
    /// # 契約
    /// - 拒む: 伸ばせなければ `RegionFull`
    /// - 後: 長さが `len` 以上。増えた部分は 0 @test(baseline_blocks_with_the_fast_path_run_the_same)
    #[flux_rs::sig(fn(&mut Self, len: u64) -> Result<(), RegionFull>)]
    fn reserve(&mut self, len: u64) -> Result<(), RegionFull>;
    /// `at` から `out` の長さだけ読む。領域の外へ出るなら何もせず `false`。
    ///
    /// # 契約
    /// - 後: 領域の中なら `at` から `out` の長さを読んで `true`。外へ出るなら何もせず `false` @test(baseline_blocks_with_the_fast_path_run_the_same)
    #[flux_rs::sig(fn(&Self, at: u64, out: &mut [u8]) -> bool)]
    fn read(&self, at: u64, out: &mut [u8]) -> bool;
    /// `at` から `len` バイトを写さずに貸せる時だけ貸す。貸せない領域では [`Region::read`] を使う。
    ///
    /// # 契約
    /// - 後: 貸せるなら `read` と同じ内容で長さは `len`。領域の外なら必ず `None` @test(views_match_the_bytes_that_can_be_read)
    #[flux_rs::sig(fn(&Self, u64, usize) -> Option<&[u8]>)]
    fn view(&self, _at: u64, _len: usize) -> Option<&[u8]> {
        None
    }
    /// `at` から `data` を書く。領域の外へ出るなら何もせず `false`。
    ///
    /// # 契約
    /// - 後: 領域の中なら `at` から `data` を書いて `true`。外へ出るなら何もせず `false` @test(baseline_blocks_with_the_fast_path_run_the_same)
    #[flux_rs::sig(fn(&mut Self, at: u64, data: &[u8]) -> bool)]
    fn write(&mut self, at: u64, data: &[u8]) -> bool;
    /// `span` を 0 にする。領域の外へ出るなら何もせず `false`。
    ///
    /// # 契約
    /// - 後: 領域の中なら `span` を 0 にして `true`。外へ出るなら何もせず `false` @test(baseline_blocks_with_the_fast_path_run_the_same)
    #[flux_rs::sig(fn(&mut Self, Range<u64>) -> bool)]
    fn zero(&mut self, span: Range<u64>) -> bool;
}

/// 翻訳したブロックが直に読み書きできる記憶の中に置いた領域 (Wasm の実行器だけが作る)。
pub trait BlockRegion: Region {
    /// 先頭の、ブロックの記憶 `env.guest` の中の番地。
    ///
    /// # 契約
    /// - 後: 先頭の、ブロックの記憶 `env.guest` の中の番地 (呼び出しの合間に動きうる) @test(baseline_blocks_with_the_fast_path_run_the_same)
    fn base(&self) -> u32;
}

/// 領域を作るもの (実行器)。領域の型は実行器ごとに決まる (trait object にしない: Flux は `Box<dyn ..>`
/// への変換を扱えず、実行器の組は試験と製品で決まっている)。
pub trait RegionSource {
    /// 作る領域。
    type Region: BlockRegion;
    /// ゲストのメモリの内容を置く領域。ブロックの記憶 `env.guest` の中に置く。
    ///
    /// # 契約
    /// - 後: ゲストのメモリの内容を置く、ブロックの記憶 `env.guest` の中の領域 @test(baseline_blocks_with_the_fast_path_run_the_same)
    #[flux_rs::sig(fn(&mut Self) -> Self::Region)]
    fn region(&mut self) -> Self::Region;
}

/// `at` から `len` バイトの範囲 (`usize` に収まり、`limit` を越えないとき)。
#[flux_rs::sig(fn(at: u64, len: usize, limit: usize) -> Option<core::ops::Range<usize>{r: r.start == at && r.end == at + len && r.end <= limit}>)]
fn span(at: u64, len: usize, limit: usize) -> Option<core::ops::Range<usize>> {
    let start = usize::try_from(at).ok()?;
    let end = start.checked_add(len)?;
    if end <= limit { Some(start..end) } else { None }
}

/// sake 自身のメモリの中の領域。
#[derive(Debug, Default)]
pub struct VecRegion {
    bytes: Vec<u8>,
}

impl Region for VecRegion {
    #[flux_rs::sig(fn(&mut Self, len: u64) -> Result<(), RegionFull>)]
    fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
        let len = usize::try_from(len).map_err(|_| RegionFull)?;
        if len > self.bytes.len() {
            self.hold(len)?;
            self.bytes.resize(len, 0);
        }
        Ok(())
    }

    #[flux_rs::sig(fn(&Self, at: u64, out: &mut [u8]) -> bool)]
    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        self.view(at, out.len()).is_some_and(|bytes| {
            out.copy_from_slice(bytes);
            true
        })
    }

    #[flux_rs::sig(fn(&Self, u64, usize) -> Option<&[u8]>)]
    fn view(&self, at: u64, len: usize) -> Option<&[u8]> {
        self.bytes.get(span(at, len, self.bytes.len())?)
    }

    #[flux_rs::sig(fn(&mut Self, at: u64, data: &[u8]) -> bool)]
    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        let limit = self.bytes.len();
        let Some(range) = span(at, data.len(), limit) else { return false };
        self.bytes.get_mut(range).is_some_and(|bytes| {
            bytes.copy_from_slice(data);
            true
        })
    }

    #[flux_rs::sig(fn(&mut Self, Range<u64>) -> bool)]
    fn zero(&mut self, Range { start: at, end }: Range<u64>) -> bool {
        let len = end.saturating_sub(at);
        let limit = self.bytes.len();
        let Ok(len) = usize::try_from(len) else { return false };
        let Some(range) = span(at, len, limit) else { return false };
        self.bytes.get_mut(range).is_some_and(|bytes| {
            bytes.fill(0);
            true
        })
    }

}

impl VecRegion {
    /// 長さを変えずに、`len` バイトまで置ける所を取る。
    ///
    /// # 契約
    /// - 拒む: `len` バイトが取れなければ `RegionFull`
    /// - 後: 足りなければ今の倍以上を取るので、少しずつ伸ばしても全体を写す回数は大きさの対数で済む。倍が取れなければ `len` だけを取る @test(growing_by_pages_moves_the_bytes_a_few_times)
    #[flux_rs::sig(fn(&mut Self, len: usize) -> Result<(), RegionFull>)]
    fn hold(&mut self, len: usize) -> Result<(), RegionFull> {
        if self.bytes.try_reserve(len.saturating_sub(self.bytes.len())).is_err() {
            let mut moved = Vec::new();
            moved.try_reserve(len).map_err(|_| RegionFull)?;
            moved.extend_from_slice(&self.bytes);
            self.bytes = moved;
        }
        Ok(())
    }
}

/// [`FIRST`] を超えたときに一度に取る大きさ。倍ずつ (192 MiB、384 MiB) にすると、線形メモリは一度伸びると戻らないので、
/// ゲストが 230 MiB の体験版 47d8 で 820 MiB まで伸びていた。
const SECOND: usize = 256 << 20;
/// 線形メモリの中の領域を初めて伸ばすときに取る大きさ。体験版の多くはゲストのメモリがこれに収まり、領域が一度も動かない。
/// 線形メモリの触らない頁はホストの物理メモリを使わない。
const FIRST: usize = 96 << 20;

/// sake_node.wasm の線形メモリの中の領域 (V8 の実行器のブロックが import して直に読み書きする)。
#[derive(Debug, Default)]
pub struct LinearRegion(VecRegion);

impl Region for LinearRegion {
    #[flux_rs::sig(fn(&mut Self, len: u64) -> Result<(), RegionFull>)]
    fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
        if self.0.bytes.is_empty() {
            // 取れなければ、要る分だけを求める。
            self.0.hold(FIRST).or_else(|_| self.0.reserve(len))?;
        }
        // 大きく取れなければ、続く `reserve` が要る分だけを取る。
        self.step(len).or_else(|_| self.0.reserve(len))?;
        self.0.reserve(len)
    }

    #[flux_rs::sig(fn(&Self, at: u64, out: &mut [u8]) -> bool)]
    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        self.0.read(at, out)
    }

    #[flux_rs::sig(fn(&Self, u64, usize) -> Option<&[u8]>)]
    fn view(&self, at: u64, len: usize) -> Option<&[u8]> {
        self.0.view(at, len)
    }

    #[flux_rs::sig(fn(&mut Self, at: u64, data: &[u8]) -> bool)]
    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        self.0.write(at, data)
    }

    #[flux_rs::sig(fn(&mut Self, Range<u64>) -> bool)]
    fn zero(&mut self, span: Range<u64>) -> bool {
        self.0.zero(span)
    }
}

impl LinearRegion {
    /// `len` バイトが初めの大きさを超えて [`SECOND`] に収まるなら、[`SECOND`] を取っておく。
    ///
    /// # 契約
    /// - 拒む: 取れなければ `RegionFull`。中身と長さは変わらない
    /// - 後: 中身と長さは変わらない @test(a_linear_region_past_the_first_size_takes_the_second_at_once)
    #[flux_rs::sig(fn(&mut Self, len: u64) -> Result<(), RegionFull>)]
    fn step(&mut self, len: u64) -> Result<(), RegionFull> {
        let len = usize::try_from(len).map_err(|_| RegionFull)?;
        if len > self.0.bytes.capacity() && len <= SECOND {
            return self.0.bytes.try_reserve(SECOND.saturating_sub(self.0.bytes.len())).map_err(|_| RegionFull);
        }
        Ok(())
    }
}

impl BlockRegion for LinearRegion {
    /// sake 自身のメモリの中の番地 (wasm32 では、ブロックが import する sake_node.wasm の線形メモリの
    /// 番地そのもの)。ほかの機械では番地が 32 ビットに収まらないことがあり、ブロックはこの領域を
    /// 読まない。
    fn base(&self) -> u32 {
        u32::clamped(self.0.bytes.as_ptr().addr())
    }
}

#[cfg(test)]
mod tests;
