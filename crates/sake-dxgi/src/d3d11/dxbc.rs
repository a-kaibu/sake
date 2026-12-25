//! シェーダの入れ物 (DXBC): 検査和を確かめ、段と入力の並びを読む。
//!
//! 検査和 ([`intact`]) の違う入れ物は、実機 (guest/d3d11shader.golden) が拒む。

use sake_save::Save;
use sake_shader::dxbc::intact;

/// 入れ物の印。
const CONTAINER: u32 = u32::from_le_bytes(*b"DXBC");

/// 命令の区画の印。
const PROGRAM: u32 = u32::from_le_bytes(*b"SHDR");

/// 版 5 の命令の区画の印。
const PROGRAM_5: u32 = u32::from_le_bytes(*b"SHEX");

/// 入力の並びの区画の印。
const INPUTS: u32 = u32::from_le_bytes(*b"ISGN");

/// シェーダの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) enum Stage {
    /// 頂点。
    #[save(1)]
    Vertex,
    /// 外殻。
    #[save(2)]
    Hull,
    /// 領域。
    #[save(3)]
    Domain,
    /// 形。
    #[save(4)]
    Geometry,
    /// 画素。
    #[save(5)]
    Pixel,
    /// 計算。
    #[save(6)]
    Compute,
}

impl Stage {
    /// 三角形を塗るときに動かす段。
    ///
    /// # 契約
    /// - 拒む: 頂点と画素の他の段は `None`
    /// - 後: 同じ段 @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) const fn drawn(self) -> Option<sake_raster::shading::program::Stage> {
        match self {
            Stage::Vertex => Some(sake_raster::shading::program::Stage::Vertex),
            Stage::Pixel => Some(sake_raster::shading::program::Stage::Pixel),
            Stage::Hull | Stage::Domain | Stage::Geometry | Stage::Compute => None,
        }
    }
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
    /// 入力のレジスタ。
    pub(super) register: usize,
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
    /// 命令の区画の語。
    pub(super) words: Vec<u32>,
}

/// `bytes` の `at` からの 4 バイトの語。
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let found = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(found.try_into().ok()?))
}

/// [`word`] の、位置として使う値。
fn place(bytes: &[u8], at: usize) -> Option<usize> {
    usize::try_from(word(bytes, at)?).ok()
}

/// 段の番号 (プログラムの版の語の上の 16 ビット)。
///
/// # 契約
/// - 拒む: 無い番号は `None`
/// - 後: 番号の段 @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (全ての語で定まる)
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
fn inputs(chunk: &[u8]) -> Option<Vec<Input>> {
    let many = place(chunk, 0)?;
    let mut found = Vec::new();
    for at in 0..many {
        let entry = at.checked_mul(24)?.checked_add(8)?;
        let name = chunk.get(place(chunk, entry)?..)?.split(|byte| *byte == 0).next()?.to_vec();
        found.push(Input { name, index: word(chunk, entry.checked_add(4)?)?, system: word(chunk, entry.checked_add(8)?)?, register: place(chunk, entry.checked_add(16)?)? });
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
fn sealed(bytes: &[u8]) -> Option<bool> {
    Some(word(bytes, 0)? == CONTAINER && place(bytes, 24)? == bytes.len() && intact(bytes))
}

/// 頂点の並びを作るときに読む、入れ物の入力の並び。命令の区画を剥がして署名だけにした入れ物
/// (D3DGetInputSignatureBlob の返す形。Unity はこれを渡す) も読む。
///
/// # 契約
/// - 拒む: 印・検査和・大きさが違うか、命令の区画があって頂点の段でないか、命令の区画も入力の並びの区画も無ければ `None`
/// - 後: 並びの順の入力 (命令の区画だけで入力の並びが無ければ空) @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) fn signature(bytes: &[u8]) -> Option<Vec<Input>> {
    if !sealed(bytes)? {
        return None;
    }
    let chunks = chunks(bytes)?;
    if let Some(code) = section(&chunks, (PROGRAM, PROGRAM_5))
        && stage(word(code, 0)? >> 16)? != Stage::Vertex
    {
        return None;
    }
    match (section(&chunks, (INPUTS, INPUTS)), section(&chunks, (PROGRAM, PROGRAM_5))) {
        (Some(found), _) => inputs(found),
        (None, Some(_)) => Some(Vec::new()),
        (None, None) => None,
    }
}

/// 入れ物 `bytes` を確かめて読む。
///
/// # 契約
/// - 拒む: 印・検査和・大きさが違うか、命令の区画が無ければ `None`
/// - 後: 段と版と入力の並びと命令の語 (同じ印の区画が並べば最後のもの) @test(sake::guests d3d11shader::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) fn parse(bytes: &[u8]) -> Option<Program> {
    if !sealed(bytes)? {
        return None;
    }
    let chunks = chunks(bytes)?;
    let code = section(&chunks, (PROGRAM, PROGRAM_5))?;
    let version = word(code, 0)?;
    let inputs = match section(&chunks, (INPUTS, INPUTS)) {
        Some(found) => inputs(found)?,
        None => Vec::new(),
    };
    Some(Program { stage: stage(version >> 16)?, model: ((version >> 4) & 0xF, version & 0xF), inputs, words: code.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect() })
}

#[cfg(test)]
mod tests {
    use super::parse;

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
