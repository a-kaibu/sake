//! 部品 (D3D_BLOB_PART) と剥がす旗 (D3DCOMPILER_STRIP_FLAGS) が、シェーダーの入れ物のどの区画を指すか。

/// 区画の印 (4 文字)。
pub type Tag = [u8; 4];

/// 入力の並び (先のものほど優先)。
const INPUTS: &[Tag] = &[*b"ISG1", *b"ISGN"];
/// 出力の並び。
const OUTPUTS: &[Tag] = &[*b"OSG5", *b"OSG1", *b"OSGN"];
/// パッチの定数の並び。
const PATCHES: &[Tag] = &[*b"PSG1", *b"PCSG"];
/// ルート署名。
const ROOTS: &[Tag] = &[*b"RTS0"];

/// 部品。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// 一つの区画の中身をそのまま。
    Raw(Tag),
    /// 区画ごとの候補 (前のものほど優先) から一つずつ選んで、新しい入れ物に入れる。
    Boxed(&'static [&'static [Tag]]),
}

/// 番号 `number` の部品。
///
/// # 契約
/// - 拒む: Windows の知らない番号なら `None`
/// - 後: 番号の部品 @test(sake::guests d3dparts::the_default_host_matches_windows) @kani(d3dcompiler_part_numbers)
///
/// 篩型で絞らない: 番号はどの値でも (知らない番号は拒む)
#[flux_rs::spec(fn(u32) -> Option<Part>)]
#[must_use]
pub const fn part(number: u32) -> Option<Part> {
    Some(match number {
        0 => Part::Boxed(&[INPUTS]),
        1 => Part::Boxed(&[OUTPUTS]),
        2 => Part::Boxed(&[INPUTS, OUTPUTS]),
        3 => Part::Boxed(&[PATCHES]),
        4 => Part::Boxed(&[INPUTS, OUTPUTS, PATCHES]),
        5 => Part::Raw(*b"SDBG"),
        6 => Part::Raw(*b"Aon9"),
        7 => Part::Raw(*b"XNAP"),
        8 => Part::Raw(*b"XNAS"),
        9 => Part::Raw(*b"SPDB"),
        10 => Part::Raw(*b"PRIV"),
        11 => Part::Boxed(&[ROOTS]),
        12 => Part::Raw(*b"ILDN"),
        0x8000 => Part::Raw(*b"SMID"),
        0x8001 => Part::Raw(*b"SDTL"),
        0x8002 => Part::Raw(*b"PERF"),
        0x8003 => Part::Raw(*b"CRPT"),
        _ => return None,
    })
}

/// D3DSetBlobPart が置ける、番号 `number` の部品の区画の印。
///
/// # 契約
/// - 拒む: 置けない番号なら `None`
/// - 後: 自分の情報 (10) は PRIV、デバッグの名前 (12) は ILDN @test(sake::guests d3dstrip::the_default_host_matches_windows) @kani(d3dcompiler_part_numbers)
///
/// 篩型で絞らない: 番号はどの値でも (置けない番号は拒む)
#[flux_rs::spec(fn(u32) -> Option<[u8; _]>)]
#[must_use]
pub const fn settable(number: u32) -> Option<Tag> {
    match number {
        10 => Some(*b"PRIV"),
        12 => Some(*b"ILDN"),
        _ => None,
    }
}

/// 旗 `flags` の D3DStripShader が印 `tag` の区画を剥がすか。
///
/// # 契約
/// - 後: 1 は反映の情報 (RDEF・STAT)、2 はデバッグの情報 (SDBG・SPDB・RPLY)、4 は試験の区画 (SMID・SDTL・PERF・CRPT)、8 は PRIV、16 は RTS0。他の旗は何も剥がさない @test(sake::guests d3dstrip::the_default_host_matches_windows) @kani(d3dcompiler_strip_flags)
///
/// 篩型で絞らない: 旗はどの値でも (知らない旗は無いのと同じ)
#[flux_rs::spec(fn(u32, [u8; _]) -> bool)]
#[must_use]
pub const fn stripped(flags: u32, tag: Tag) -> bool {
    let flag = match &tag {
        b"RDEF" | b"STAT" => 1,
        b"SDBG" | b"SPDB" | b"RPLY" => 2,
        b"SMID" | b"SDTL" | b"PERF" | b"CRPT" => 4,
        b"PRIV" => 8,
        b"RTS0" => 16,
        _ => 0,
    };
    flags & flag != 0
}
