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
//! fn blocks<R: sake_wasm::region::BlockRegion>() {}
//! blocks::<sake_wasm::region::VecRegion>();
//! ```
//!
//! 領域が伸びると中身の番地が動くことがある。ブロックは呼ばれるたびに、状態の記憶の
//! [`crate::abi::REGION_BASE`] から先頭の番地を読むので、呼び出しの間で動いても構わない。呼び出しの
//! 間 (ブロックの実行中) には伸ばさない。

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
    /// - 前: なし
    /// - 拒む: 伸ばせなければ `RegionFull`
    /// - 後: 長さが `len` 以上。増えた部分は 0 @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn reserve(&mut self, len: u64) -> Result<(), RegionFull>;
    /// `at` から `out` の長さだけ読む。領域の外へ出るなら何もせず `false`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 領域の中なら `at` から `out` の長さを読んで `true`。外へ出るなら何もせず `false` @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 変える: out
    fn read(&self, at: u64, out: &mut [u8]) -> bool;
    /// `at` から `data` を書く。領域の外へ出るなら何もせず `false`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 領域の中なら `at` から `data` を書いて `true`。外へ出るなら何もせず `false` @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 変える: self
    fn write(&mut self, at: u64, data: &[u8]) -> bool;
    /// `at` から `len` バイトを 0 にする。領域の外へ出るなら何もせず `false`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 領域の中なら `at` から `len` バイトを 0 にして `true`。外へ出るなら何もせず `false` @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 変える: self
    fn zero(&mut self, at: u64, len: u64) -> bool;
}

/// 翻訳したブロックが直に読み書きできる記憶の中に置いた領域 (Wasm の実行器だけが作る)。
pub trait BlockRegion: Region {
    /// 先頭の、ブロックの記憶 `env.guest` の中の番地。
    ///
    /// # 契約
    /// - 前: なし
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
    /// - 前: なし
    /// - 後: ゲストのメモリの内容を置く、ブロックの記憶 `env.guest` の中の領域 @test(baseline_blocks_with_the_fast_path_run_the_same)
    /// - 変える: self
    fn region(&mut self) -> Self::Region;
}

/// # 契約
/// - 前: なし
/// - 後: `len` を u64 で (収まらなければ u64::MAX)
fn len64(len: usize) -> u64 {
    sake_cpu::integer::u64_from_usize(len)
}

/// `at` から `len` バイトの範囲 (`usize` に収まり、`limit` を越えないとき)。
///
/// # 契約
/// - 前: なし
/// - 拒む: usize に収まらないか `limit` を越えるなら `None`
/// - 後: `at` から `len` バイトの範囲
fn span(at: u64, len: u64, limit: usize) -> Option<core::ops::Range<usize>> {
    let start = usize::try_from(at).ok()?;
    let end = start.checked_add(usize::try_from(len).ok()?)?;
    (end <= limit).then_some(start..end)
}

/// sake 自身のメモリの中の領域。
#[derive(Debug, Default)]
pub struct VecRegion {
    bytes: Vec<u8>,
}

impl Region for VecRegion {
    fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
        let len = usize::try_from(len).map_err(|_| RegionFull)?;
        if len > self.bytes.len() {
            self.bytes.try_reserve_exact(len.saturating_sub(self.bytes.len())).map_err(|_| RegionFull)?;
            self.bytes.resize(len, 0);
        }
        Ok(())
    }

    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        let Some(range) = span(at, len64(out.len()), self.bytes.len()) else { return false };
        self.bytes.get(range).is_some_and(|bytes| {
            out.copy_from_slice(bytes);
            true
        })
    }

    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        let limit = self.bytes.len();
        let Some(range) = span(at, len64(data.len()), limit) else { return false };
        self.bytes.get_mut(range).is_some_and(|bytes| {
            bytes.copy_from_slice(data);
            true
        })
    }

    fn zero(&mut self, at: u64, len: u64) -> bool {
        let limit = self.bytes.len();
        let Some(range) = span(at, len, limit) else { return false };
        self.bytes.get_mut(range).is_some_and(|bytes| {
            bytes.fill(0);
            true
        })
    }

}

/// sake_node.wasm の線形メモリの中の領域 (V8 の実行器のブロックが import して直に読み書きする)。
#[derive(Debug, Default)]
pub struct LinearRegion(VecRegion);

impl Region for LinearRegion {
    fn reserve(&mut self, len: u64) -> Result<(), RegionFull> {
        self.0.reserve(len)
    }

    fn read(&self, at: u64, out: &mut [u8]) -> bool {
        self.0.read(at, out)
    }

    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        self.0.write(at, data)
    }

    fn zero(&mut self, at: u64, len: u64) -> bool {
        self.0.zero(at, len)
    }
}

impl BlockRegion for LinearRegion {
    /// sake 自身のメモリの中の番地 (wasm32 では、ブロックが import する sake_node.wasm の線形メモリの
    /// 番地そのもの)。ほかの機械では番地が 32 ビットに収まらないことがあり、ブロックはこの領域を
    /// 読まない。
    fn base(&self) -> u32 {
        sake_cpu::integer::saturating_u32_from_usize(self.0.bytes.as_ptr().addr())
    }
}
