//! シェーダの入れ物 (DXBC): 検査和を確かめ、段と入力の並びを読む。
//!
//! 検査和は、入れ物の先頭 20 バイトの後ろの MD5 で、最後の区画の並びだけが違う (長さのビット数が区画の頭に、
//! その 1/4 に 1 を立てた値が区画の末尾にある)。実機 (guest/d3d11shader.golden) は検査和の違う入れ物を拒む。

/// MD5 の足す定数。
static SINES: [u32; 64] = [
    0xD76A_A478, 0xE8C7_B756, 0x2420_70DB, 0xC1BD_CEEE, 0xF57C_0FAF, 0x4787_C62A, 0xA830_4613, 0xFD46_9501,
    0x6980_98D8, 0x8B44_F7AF, 0xFFFF_5BB1, 0x895C_D7BE, 0x6B90_1122, 0xFD98_7193, 0xA679_438E, 0x49B4_0821,
    0xF61E_2562, 0xC040_B340, 0x265E_5A51, 0xE9B6_C7AA, 0xD62F_105D, 0x0244_1453, 0xD8A1_E681, 0xE7D3_FBC8,
    0x21E1_CDE6, 0xC337_07D6, 0xF4D5_0D87, 0x455A_14ED, 0xA9E3_E905, 0xFCEF_A3F8, 0x676F_02D9, 0x8D2A_4C8A,
    0xFFFA_3942, 0x8771_F681, 0x6D9D_6122, 0xFDE5_380C, 0xA4BE_EA44, 0x4BDE_CFA9, 0xF6BB_4B60, 0xBEBF_BC70,
    0x289B_7EC6, 0xEAA1_27FA, 0xD4EF_3085, 0x0488_1D05, 0xD9D4_D039, 0xE6DB_99E5, 0x1FA2_7CF8, 0xC4AC_5665,
    0xF429_2244, 0x432A_FF97, 0xAB94_23A7, 0xFC93_A039, 0x655B_59C3, 0x8F0C_CC92, 0xFFEF_F47D, 0x8584_5DD1,
    0x6FA8_7E4F, 0xFE2C_E6E0, 0xA301_4314, 0x4E08_11A1, 0xF753_7E82, 0xBD3A_F235, 0x2AD7_D2BB, 0xEB86_D391,
];

/// MD5 の回す数 (4 段ごとに 4 つ)。
static TURNS: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];

/// MD5 の始めの状態。
const START: [u32; 4] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];

/// 区画のバイト数。
const BLOCK: usize = 64;

/// 入れ物の印。
const CONTAINER: u32 = u32::from_le_bytes(*b"DXBC");

/// 命令の区画の印。
const PROGRAM: u32 = u32::from_le_bytes(*b"SHDR");

/// 版 5 の命令の区画の印。
const PROGRAM_5: u32 = u32::from_le_bytes(*b"SHEX");

/// 入力の並びの区画の印。
const INPUTS: u32 = u32::from_le_bytes(*b"ISGN");

/// シェーダの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Stage {
    /// 頂点。
    Vertex,
    /// 外殻。
    Hull,
    /// 領域。
    Domain,
    /// 形。
    Geometry,
    /// 画素。
    Pixel,
    /// 計算。
    Compute,
}

/// 入力の並びの一つ。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Input {
    /// 意味の名前。
    pub(super) name: Vec<u8>,
    /// 意味の番号。
    pub(super) index: u32,
    /// システムの値の種類 (0 は頂点バッファから来る)。
    pub(super) system: u32,
}

/// 読んだシェーダ。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Program {
    /// 段。
    pub(super) stage: Stage,
    /// シェーダの版 (上の桁と下の桁)。
    pub(super) model: (u32, u32),
    /// 入力の並び。
    pub(super) inputs: Vec<Input>,
}

/// `bytes` の `at` からの 4 バイトの語。
///
/// # 契約
/// - 拒む: 外なら `None`
/// - 後: リトルエンディアンの語
///
/// 篩型で絞らない: 位置はどの値でも (外は拒む)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u32>)]
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let found = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(found.try_into().ok()?))
}

/// [`word`] の、位置として使う値。
///
/// # 契約
/// - 拒む: 外なら `None`
/// - 後: 語の値
///
/// 篩型で絞らない: 位置はどの値でも (外は拒む)
#[flux_rs::spec(fn(&[u8], usize) -> Option<usize>)]
fn place(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(word(bytes, at)?).ok()
}

/// MD5 の一つの区画。
///
/// # 契約
/// - 後: RFC 1321 の区画の計算 @test(the_checksum_is_md5_with_another_tail)
///
/// 篩型で絞らない: 状態と区画はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn([u32; _], &[u32; _]) -> [u32; _])]
fn mix(state: [u32; 4], block: &[u32; 16]) -> [u32; 4] {
    let [mut a, mut b, mut c, mut d] = state;
    for (at, sine) in SINES.iter().enumerate() {
        let (round, step) = (at / 16, at % 16);
        let (bits, from) = match round {
            0 => ((b & c) | (!b & d), step),
            1 => ((d & b) | (!d & c), step.wrapping_mul(5).wrapping_add(1) % 16),
            2 => (b ^ c ^ d, step.wrapping_mul(3).wrapping_add(5) % 16),
            _ => (c ^ (b | !d), step.wrapping_mul(7) % 16),
        };
        let word = block.get(from).copied().unwrap_or(0);
        let turn = TURNS.get(round).and_then(|turns| turns.get(at % 4)).copied().unwrap_or(0);
        let sum = bits.wrapping_add(a).wrapping_add(*sine).wrapping_add(word);
        (a, d, c, b) = (d, c, b, b.wrapping_add(sum.rotate_left(turn)));
    }
    let [w, x, y, z] = state;
    [w.wrapping_add(a), x.wrapping_add(b), y.wrapping_add(c), z.wrapping_add(d)]
}

/// 64 バイトまでの `bytes` を、足りない所を 0 にした 16 語にする。
///
/// # 契約
/// - 後: リトルエンディアンの 16 語
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u8]) -> [u32; _])]
fn block(bytes: &[u8]) -> [u32; 16] {
    let mut words = [0u32; 16];
    for (word, four) in words.iter_mut().zip(bytes.chunks(4)) {
        let mut filled = [0u8; 4];
        for (into, byte) in filled.iter_mut().zip(four) {
            *into = *byte;
        }
        *word = u32::from_le_bytes(filled);
    }
    words
}

/// 入れ物の検査和 (先頭 20 バイトの後ろの `body` について)。
///
/// # 契約
/// - 拒む: 長さが 32 ビットに収まらなければ `None`
/// - 後: DXBC の検査和 @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(the_checksum_is_md5_with_another_tail)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<[u32; _]>)]
fn checksum(body: &[u8]) -> Option<[u32; 4]> {
    let (blocks, left) = body.as_chunks::<BLOCK>();
    let mut state = START;
    for whole in blocks {
        state = mix(state, &block(whole));
    }
    let mut rest = left.to_vec();
    rest.push(0x80);
    let bits = u32::try_from(body.len()).ok()?.wrapping_mul(8);
    let mut last = [0u32; 16];
    if rest.len() > 56 {
        state = mix(state, &block(&rest));
    } else {
        // 長さが区画の頭に入り、残りのバイトはその後ろへずれる。
        for (into, word) in last.iter_mut().skip(1).zip(block(&rest)) {
            *into = word;
        }
    }
    last[0] = bits;
    last[15] = (bits >> 2) | 1;
    Some(mix(state, &last))
}

/// 段の番号 (プログラムの版の語の上の 16 ビット)。
///
/// # 契約
/// - 拒む: 無い番号は `None`
/// - 後: 番号の段 @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn(u32) -> Option<Stage>)]
const fn stage(kind: u32) -> Option<Stage> {
    match kind {
        0 => Some(Stage::Pixel),
        1 => Some(Stage::Vertex),
        2 => Some(Stage::Geometry),
        3 => Some(Stage::Hull),
        4 => Some(Stage::Domain),
        5 => Some(Stage::Compute),
        _ => None,
    }
}

/// 入力の並びの区画 (ISGN) を読む。
///
/// # 契約
/// - 拒む: 区画の外を指していれば `None`
/// - 後: 並びの順の入力 @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<Input>>)]
fn inputs(chunk: &[u8]) -> Option<Vec<Input>> {
    let many = place(chunk, 0)?;
    let mut found = Vec::new();
    for at in 0..many {
        let entry = at.checked_mul(24)?.checked_add(8)?;
        let name = chunk.get(place(chunk, entry)?..)?.split(|byte| *byte == 0).next()?.to_vec();
        found.push(Input { name, index: word(chunk, entry.checked_add(4)?)?, system: word(chunk, entry.checked_add(8)?)? });
    }
    Some(found)
}

/// 入れ物の `at` 番目の区画の、印と中身。
///
/// # 契約
/// - 拒む: 区画が入れ物の外なら `None`
/// - 後: 位置の表の `at` 番目の指す区画 @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (外は拒む)
#[flux_rs::spec(fn(&[u8], usize) -> Option<(u32, &[u8])>)]
fn chunk(bytes: &[u8], at: usize) -> Option<(u32, &[u8])> {
    let start = place(bytes, at.checked_mul(4)?.checked_add(32)?)?;
    let head = start.checked_add(8)?;
    let body = bytes.get(head..head.checked_add(place(bytes, start.checked_add(4)?)?)?)?;
    Some((word(bytes, start)?, body))
}

/// 入れ物の全ての区画の、印と中身。
///
/// # 契約
/// - 拒む: 入れ物の外を指す区画が一つでもあれば `None`
/// - 後: 位置の表の順の区画 @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Vec<(u32, &[u8])>>)]
fn chunks(bytes: &[u8]) -> Option<Vec<(u32, &[u8])>> {
    let mut found = Vec::new();
    for at in 0..place(bytes, 28)? {
        found.push(chunk(bytes, at)?);
    }
    Some(found)
}

/// 印が `wanted` のどちらかの、最後の区画の中身。
///
/// # 契約
/// - 拒む: その印の区画が無ければ `None`
/// - 後: 並びの順で最後の区画 @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[(u32, &[u8])], (u32, u32)) -> Option<&[u8]>)]
fn section<'a>(chunks: &[(u32, &'a [u8])], wanted: (u32, u32)) -> Option<&'a [u8]> {
    for &(tag, found) in chunks.iter().rev() {
        if tag == wanted.0 || tag == wanted.1 {
            return Some(found);
        }
    }
    None
}

/// 入れ物 `bytes` の印・大きさ・検査和が正しいか。
///
/// # 契約
/// - 拒む: 先頭の語が足りなければ `None`
/// - 後: 三つとも正しければ真 @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<bool>)]
fn sealed(bytes: &[u8]) -> Option<bool> {
    let known: [u32; 4] = [word(bytes, 4)?, word(bytes, 8)?, word(bytes, 12)?, word(bytes, 16)?];
    let sum = checksum(bytes.get(20..)?)?;
    Some(word(bytes, 0)? == CONTAINER && place(bytes, 24)? == bytes.len() && sum == known)
}

/// 入れ物 `bytes` を確かめて読む。
///
/// # 契約
/// - 拒む: 印・検査和・大きさが違うか、命令の区画が無ければ `None`
/// - 後: 段と版と入力の並び (同じ印の区画が並べば最後のもの) @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[u8]) -> Option<Program>)]
pub(super) fn parse(bytes: &[u8]) -> Option<Program> {
    if !sealed(bytes)? {
        return None;
    }
    let chunks = chunks(bytes)?;
    let version = word(section(&chunks, (PROGRAM, PROGRAM_5))?, 0)?;
    let inputs = match section(&chunks, (INPUTS, INPUTS)) {
        Some(found) => inputs(found)?,
        None => Vec::new(),
    };
    Some(Program { stage: stage(version >> 16)?, model: ((version >> 4) & 0xF, version & 0xF), inputs })
}

#[cfg(test)]
mod tests {
    use super::{START, block, checksum, mix, parse};

    /// 一つの区画の計算は RFC 1321 の MD5 (「abc」の値) で、入れ物の検査和は末尾の並びだけが違う。
    #[test]
    fn the_checksum_is_md5_with_another_tail() {
        let mut text = [0u8; 64];
        text[..4].copy_from_slice(b"abc\x80");
        text[56] = 24;
        let digest: Vec<u8> = mix(START, &block(&text)).into_iter().flat_map(u32::to_le_bytes).collect();
        assert_eq!(digest, [0x90, 0x01, 0x50, 0x98, 0x3C, 0xD2, 0x4F, 0xB0, 0xD6, 0x96, 0x3F, 0x7D, 0x28, 0xE1, 0x7F, 0x72]);
        let mut tail = [0u8; 64];
        tail[0] = 24;
        tail[4..8].copy_from_slice(b"abc\x80");
        tail[60] = 7;
        assert_eq!(checksum(b"abc"), Some(mix(START, &block(&tail))));
    }

    /// 印だけの入れ物は、どの長さでも読まない。
    #[test]
    fn a_truncated_container_is_refused() {
        for len in 0..40 {
            let mut bytes = b"DXBC".to_vec();
            bytes.resize(len, 0);
            assert_eq!(parse(&bytes), None);
        }
    }
}
