//! DXBC の入れ物 (シェーダーの語・反射の情報・根の署名などの部分を名前付きで束ねた塊) の計算値と組み立て。
//!
//! 入れ物を読む規則 (部分の並び方の確かめ方) は DLL ごとに違うので、読む DLL が持つ。

/// 計算値の欄の始まり (名前の後)。
const SUM: usize = 4;
/// 計算値が覆う所の始まり (名前と計算値の後)。
const COVERED: usize = 20;
/// 前書きの大きさ (部分の番地の並びの始まり)。
const HEADER: u32 = 32;
/// 部分の頭 (名前と大きさ) の大きさ。
const PART_HEAD: u32 = 8;
/// MD5 の塊の大きさ。
const BLOCK: usize = 64;

/// MD5 の回ごとの混ぜ方。
#[derive(Clone, Copy, Debug)]
enum Mix {
    /// b で c と d を選ぶ。
    Choose,
    /// d で b と c を選ぶ。
    Carry,
    /// 三つの排他的論理和。
    Parity,
    /// c と、b か d の否定。
    Lean,
}

/// MD5 の一回 (16 段)。
#[derive(Debug)]
struct Round {
    /// 混ぜ方。
    mix: Mix,
    /// 左へ回す数 (四段で一巡り)。
    turns: [u32; 4],
    /// 段ごとに読む語の番号。
    order: [usize; 16],
    /// 段ごとに足す数 (2 の 32 乗と正弦の絶対値の積の整数部)。
    sines: [u32; 16],
}

/// MD5 の四回。
static ROUNDS: [Round; 4] = [
    Round {
        mix: Mix::Choose,
        turns: [7, 12, 17, 22],
        order: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
        sines: [0xD76A_A478, 0xE8C7_B756, 0x2420_70DB, 0xC1BD_CEEE, 0xF57C_0FAF, 0x4787_C62A, 0xA830_4613, 0xFD46_9501, 0x6980_98D8, 0x8B44_F7AF, 0xFFFF_5BB1, 0x895C_D7BE, 0x6B90_1122, 0xFD98_7193, 0xA679_438E, 0x49B4_0821],
    },
    Round {
        mix: Mix::Carry,
        turns: [5, 9, 14, 20],
        order: [1, 6, 11, 0, 5, 10, 15, 4, 9, 14, 3, 8, 13, 2, 7, 12],
        sines: [0xF61E_2562, 0xC040_B340, 0x265E_5A51, 0xE9B6_C7AA, 0xD62F_105D, 0x0244_1453, 0xD8A1_E681, 0xE7D3_FBC8, 0x21E1_CDE6, 0xC337_07D6, 0xF4D5_0D87, 0x455A_14ED, 0xA9E3_E905, 0xFCEF_A3F8, 0x676F_02D9, 0x8D2A_4C8A],
    },
    Round {
        mix: Mix::Parity,
        turns: [4, 11, 16, 23],
        order: [5, 8, 11, 14, 1, 4, 7, 10, 13, 0, 3, 6, 9, 12, 15, 2],
        sines: [0xFFFA_3942, 0x8771_F681, 0x6D9D_6122, 0xFDE5_380C, 0xA4BE_EA44, 0x4BDE_CFA9, 0xF6BB_4B60, 0xBEBF_BC70, 0x289B_7EC6, 0xEAA1_27FA, 0xD4EF_3085, 0x0488_1D05, 0xD9D4_D039, 0xE6DB_99E5, 0x1FA2_7CF8, 0xC4AC_5665],
    },
    Round {
        mix: Mix::Lean,
        turns: [6, 10, 15, 21],
        order: [0, 7, 14, 5, 12, 3, 10, 1, 8, 15, 6, 13, 4, 11, 2, 9],
        sines: [0xF429_2244, 0x432A_FF97, 0xAB94_23A7, 0xFC93_A039, 0x655B_59C3, 0x8F0C_CC92, 0xFFEF_F47D, 0x8584_5DD1, 0x6FA8_7E4F, 0xFE2C_E6E0, 0xA301_4314, 0x4E08_11A1, 0xF753_7E82, 0xBD3A_F235, 0x2AD7_D2BB, 0xEB86_D391],
    },
];

/// MD5 の一塊を混ぜた状態。
///
/// # 契約
/// - 後: MD5 の一塊の圧縮 @test(sake::guests d3dstrip::the_default_host_matches_windows)
///
/// 篩型で絞らない: 状態と語はどの値でも
#[flux_rs::spec(fn([u32; 4], &[u32; 16]) -> [u32; 4])]
fn mixed(state: [u32; 4], words: &[u32; 16]) -> [u32; 4] {
    let [mut a, mut b, mut c, mut d] = state;
    for round in &ROUNDS {
        for ((at, sine), turn) in round.order.iter().zip(&round.sines).zip(round.turns.iter().cycle()) {
            let mix = match round.mix {
                Mix::Choose => (b & c) | (!b & d),
                Mix::Carry => (d & b) | (!d & c),
                Mix::Parity => b ^ c ^ d,
                Mix::Lean => c ^ (b | !d),
            };
            let word = words.get(*at).copied().unwrap_or(0);
            let sum = a.wrapping_add(mix).wrapping_add(*sine).wrapping_add(word);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(sum.rotate_left(*turn));
        }
    }
    let [a0, b0, c0, d0] = state;
    [a0.wrapping_add(a), b0.wrapping_add(b), c0.wrapping_add(c), d0.wrapping_add(d)]
}

/// 64 バイトまでの `bytes` を小さい桁からの 16 語にする (足りない所は 0)。
///
/// # 契約
/// - 後: `bytes` の後を 0 で埋めた 64 バイトの語 @test(sake::guests d3dstrip::the_default_host_matches_windows) @kani(dxbc_words_keep_the_bytes)
///
/// 篩型で絞らない: バイトはどの値でも
#[flux_rs::spec(fn(&[u8]) -> [u32; 16])]
fn words_of(bytes: &[u8]) -> [u32; 16] {
    let mut words = [0u32; 16];
    for (word, chunk) in words.iter_mut().zip(bytes.chunks(4)) {
        let mut four = [0u8; 4];
        for (to, from) in four.iter_mut().zip(chunk) {
            *to = *from;
        }
        *word = u32::from_le_bytes(four);
    }
    words
}

/// 入れ物 `container` (先頭から全部) の計算値。
///
/// # 契約
/// - 後: 計算値の後ろのバイトの MD5 で、終わりの埋め方だけが違う: ビットの数を終わりの塊の先頭の語に、その 4 分の 1 に 1 を立てた数を最後の語に置く @test(sake::guests d3dstrip::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも
#[flux_rs::spec(fn(&[u8]) -> [u8; 16])]
fn checksum(container: &[u8]) -> [u8; 16] {
    let data = container.get(COVERED..).unwrap_or(&[]);
    let mut state = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];
    let (blocks, rest) = data.as_chunks::<BLOCK>();
    for block in blocks {
        state = mixed(state, &words_of(block));
    }
    // 入れ物の大きさは 32 ビットなので、ビットの数の下の 32 ビットだけを置く
    let [b0, b1, b2, b3, ..] = data.len().to_le_bytes();
    let bits = u32::from_le_bytes([b0, b1, b2, b3]).wrapping_mul(8);
    let last = (bits >> 2) | 1;
    let mut tail = rest.to_vec();
    tail.push(0x80);
    let mut closing = if tail.len() > 56 {
        state = mixed(state, &words_of(&tail));
        Vec::new()
    } else {
        tail
    };
    let mut block = bits.to_le_bytes().to_vec();
    block.append(&mut closing);
    let mut words = words_of(&block);
    if let Some(end) = words.last_mut() {
        *end = last;
    }
    state = mixed(state, &words);
    let mut sum = [0u8; 16];
    for (to, from) in sum.iter_mut().zip(state.into_iter().flat_map(u32::to_le_bytes)) {
        *to = from;
    }
    sum
}

/// 入れ物 `container` (先頭から全部) の計算値の欄が、中身の計算値と合うか。
///
/// # 契約
/// - 後: 名前の後ろの 16 バイトが [`checksum`] と同じか。欄まで届かない入れ物なら偽 @test(sake::guests d3dparts::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(in crate::win) fn intact(container: &[u8]) -> bool {
    container.get(SUM..COVERED) == Some(checksum(container).as_slice())
}

/// 部分 (名前と中身) の並び `parts` を入れ物に組み立てる。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらなければ `None`
/// - 後: 前書き、部分の番地の並び、隙間の無い部分の並び。計算値は [`checksum`] @test(sake::guests d3dstrip::the_default_host_matches_windows)
///
/// 篩型で絞らない: 部分はどれでも
#[flux_rs::spec(fn(&[([u8; 4], &[u8])]) -> Option<Vec<u8>>)]
pub(in crate::win) fn assemble(parts: &[([u8; 4], &[u8])]) -> Option<Vec<u8>> {
    let mut container = packed(parts)?;
    let sum = checksum(&container);
    for (to, from) in container.iter_mut().skip(SUM).zip(sum) {
        *to = from;
    }
    Some(container)
}

/// 計算値の欄が 0 の、`parts` の入れ物。
///
/// # 契約
/// - 拒む: 大きさが 32 ビットに収まらなければ `None`
/// - 後: 前書き、部分の番地の並び、隙間の無い部分の並び @test(sake::guests d3dstrip::the_default_host_matches_windows) @kani(dxbc_parts_stand_where_the_header_says)
///
/// 篩型で絞らない: 部分はどれでも
#[flux_rs::spec(fn(&[([u8; 4], &[u8])]) -> Option<Vec<u8>>)]
fn packed(parts: &[([u8; 4], &[u8])]) -> Option<Vec<u8>> {
    let count = u32::try_from(parts.len()).ok()?;
    let mut end = count.checked_mul(4)?.checked_add(HEADER)?;
    let mut offsets = Vec::new();
    let mut bodies = Vec::new();
    for (tag, body) in parts {
        let size = u32::try_from(body.len()).ok()?;
        offsets.extend(end.to_le_bytes());
        end = end.checked_add(PART_HEAD)?.checked_add(size)?;
        bodies.extend(*tag);
        bodies.extend(size.to_le_bytes());
        bodies.extend_from_slice(body);
    }
    let mut container = b"DXBC".to_vec();
    container.extend([0; 16]);
    for word in [1, end, count] {
        container.extend(word.to_le_bytes());
    }
    container.append(&mut offsets);
    container.append(&mut bodies);
    Some(container)
}

#[cfg(kani)]
mod proofs;
