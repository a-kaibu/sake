//! 番地と大きさの計算。ゲストのメモリには触れず、値だけで決まる。

#[cfg(test)]
mod tests;

/// `base` から `stride` バイトおきに並ぶ要素。
#[derive(Clone, Copy, Debug)]
pub struct Array {
    /// 0 番の番地 (か位置)。
    pub base: u32,
    /// 要素の間隔。
    pub stride: u32,
}

impl Array {
    /// `index` 番の要素の番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `base + index * stride` @test(an_element_is_where_wide_arithmetic_puts_it)
    ///
    /// 篩型で絞らない: どの値でも (収まらなければ拒む)
    #[must_use]
    pub const fn at(self, index: u32) -> Option<u32> {
        match index.checked_mul(self.stride) {
            Some(skip) => self.base.checked_add(skip),
            None => None,
        }
    }
}

/// 32 ビットの語 `count` 個のバイト数。収まらなければ最大の値 (読み書きが拒まれる大きさ)。
///
/// # 契約
/// - 後: `count * 4` を `u32::MAX` で止めた値 @test(words_take_four_bytes_each)
///
/// 篩型で絞らない: どの値でも (収まらなければ最大の値)
#[must_use]
pub const fn dword_bytes(count: u32) -> u32 {
    count.saturating_mul(4)
}

/// 定数の番号の並び。
#[derive(Clone, Copy, Debug)]
pub struct Registers {
    /// 番号の数。
    pub count: u32,
    /// 番号一つの語の数。
    pub width: u32,
}

/// 続いた番号。
#[derive(Clone, Copy, Debug)]
pub struct Span {
    /// 初めの番号。
    pub first: u32,
    /// 番号の数。
    pub count: u32,
}

impl Registers {
    /// `span` の番号の終わり。
    ///
    /// # 契約
    /// - 拒む: 範囲が並びの外へ出れば `None`
    /// - 後: 終わりの番号 (含まない) @test(a_span_ends_inside_the_registers)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub fn end(self, span: Span) -> Option<u32> {
        span.first.checked_add(span.count).filter(|end| *end <= self.count)
    }

    /// `count` 個の番号の語の数。
    ///
    /// # 契約
    /// - 後: `count * width` を `u32::MAX` で止めた値 @test(a_span_ends_inside_the_registers)
    ///
    /// 篩型で絞らない: どの値でも (収まらなければ最大の値)
    #[must_use]
    pub const fn words(self, count: u32) -> u32 {
        count.saturating_mul(self.width)
    }
}

/// バイト数の合計。
///
/// # 契約
/// - 後: 全ての和を `u64::MAX` で止めた値 @test(the_total_is_the_sum)
///
/// 篩型で絞らない: どの値でも (収まらなければ最大の値)
pub fn total(lengths: impl IntoIterator<Item = u32>) -> u64 {
    lengths.into_iter().fold(0, |sum, length| sum.saturating_add(u64::from(length)))
}

/// 装置の持つテクスチャのメモリの量 (バイト)。実機の答えは装置ごとに違い、CI の Windows の値。
pub const TEXTURE_MEMORY: u64 = 1 << 32;
/// 答えの刻み (バイト)。
pub const MEMORY_STEP: u64 = 1 << 20;
/// 答えの最大: 32 ビットに収まる最大の [`MEMORY_STEP`] の倍数。
pub const MOST_MEMORY: u64 = 0xFFF0_0000;

/// DEFAULT の資源が `used` バイトのときの、使えるテクスチャのメモリの答え。
///
/// # 契約
/// - 後: 装置のメモリから `used` を引いた量に最も近い 1 MiB の倍数。32 ビットに収まらなければ収まる最大の倍数 @test(the_memory_left_is_a_whole_step) @kani(d3d9_texture_memory)
///
/// 篩型で絞らない: 量はどの値でも (装置のメモリより多ければ 0)
#[must_use]
pub fn texture_memory_left(used: u64) -> u32 {
    let left = TEXTURE_MEMORY.saturating_sub(used).saturating_add(MEMORY_STEP / 2);
    let steps = (left / MEMORY_STEP).saturating_mul(MEMORY_STEP);
    let [first, second, third, fourth, ..] = steps.min(MOST_MEMORY).to_le_bytes();
    u32::from_le_bytes([first, second, third, fourth])
}

/// D3DGAMMARAMP の語の数 (16 ビットの値が三色の 256 個ずつ)。
pub const RAMP: usize = 384;

/// 作ったばかりの装置の表。
///
/// # 契約
/// - 後: どの色も番号そのままの値 @test(the_first_ramp_is_the_identity)
#[must_use]
pub fn identity_ramp() -> Box<[u32]> {
    // 一語に、隣り合う二つの値が下から並ぶ。
    (0..3).flat_map(|_| (0u32..256).step_by(2)).map(|low| (low | 1) << 16 | low).collect()
}

/// IDirect3DDevice9::SetVertexShaderConstantF などが受ける、シェーダーの版。
///
/// 実機 (guest/d3d9caps.golden): 最も高いビット (デバッグの版の印) を除いた 31 と 32 と、220 を受ける。
///
/// # 契約
/// - 後: 31・32・0x8000001f・0x80000020・220 なら真 @test(only_the_measured_versions_are_known) @kani(d3d9_versions)
///
/// 篩型で絞らない: 版はどの値でも (全ての語で定まる)
#[must_use]
pub const fn known_version(version: u32) -> bool {
    matches!(version & 0x7FFF_FFFF, 31 | 32) || version == 220
}
