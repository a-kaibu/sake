//! 一つのスレッドの、スレッドごとの変数の塊と、そのスレッドが終わるときに呼ぶ関数 (`_tlv_atexit`)。

use sake_macho::Template;

use crate::thread::Destructor;

/// 変数の塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    /// 確保した番地 (返すときに使う)。
    pub raw: u64,
    /// 揃えた始まり。
    pub at: u64,
}

/// 一つのスレッドの変数。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Variables {
    block: Option<Block>,
    later: Vec<Destructor>,
}

/// `template` の塊を揃えて置くために、16 バイトに揃う確保に頼む長さ。
///
/// # 契約
/// - 後: どの確保の中にも、揃えた `len` バイトが収まる。0 にはならない @test(a_block_fits_in_what_was_asked)
#[must_use]
pub fn asked(template: &Template) -> u64 {
    template.len.saturating_add(template.align.saturating_sub(1)).max(1)
}

impl Variables {
    /// 塊があれば、その始まりから `offset` 先の番地。
    ///
    /// # 契約
    /// - 後: 置いた塊の中の番地 @test(a_block_fits_in_what_was_asked)
    #[must_use]
    pub fn address(&self, offset: u64) -> Option<u64> {
        self.block.map(|block| block.at.wrapping_add(offset))
    }

    /// `raw` から確保した塊を置き、揃えた始まりを返す。始まりが 64 ビットに書けなければ `None`。
    ///
    /// # 契約
    /// - 後: 始まりは `align` の倍数で、`raw` 以上 `raw + align` 未満 @test(a_block_fits_in_what_was_asked)
    pub fn place(&mut self, raw: u64, template: &Template) -> Option<u64> {
        let at = raw.checked_next_multiple_of(template.align)?;
        self.block = Some(Block { raw, at });
        Some(at)
    }

    /// 終わるときに呼ぶ関数を足す。
    pub fn later(&mut self, function: Destructor) {
        self.later.push(function);
    }

    /// 次に呼ぶ関数。後に足したものから。
    ///
    /// # 契約
    /// - 後: 足した逆の順で、呼んでいる間に足したものは次に来る @test(the_last_function_runs_first)
    pub fn next_function(&mut self) -> Option<Destructor> {
        self.later.pop()
    }

    /// 塊を手放し、返す番地を返す。
    pub fn release(&mut self) -> Option<u64> {
        self.block.take().map(|block| block.raw)
    }
}

#[cfg(test)]
mod tests;
