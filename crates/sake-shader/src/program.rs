//! シェーダーの本体 (SHDR・SHEX) と 9 の代の本体 (Aon9) から、版・機能レベル・要る機能・組の大きさを読む。

use sake_save::Save;
use super::body::Body;

/// 反映が本体から読む値。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Program {
    /// 版の語 (上の 16 ビットが段、下が版)。
    #[save(1)]
    pub version: u32,
    /// 全体の旗の宣言から要る機能 (D3D_SHADER_REQUIRES)。
    #[save(2)]
    pub needs: u32,
    /// 組の大きさ (宣言が無ければ全て 0)。
    #[save(3)]
    pub group: [u32; 3],
}

/// 全体の旗の宣言 `token` が要る機能 (D3D_SHADER_REQUIRES)。
///
/// # 契約
/// - 後: 倍精度 1・先の深度の判定 2・最小の精度 0x10・11.1 の倍精度 0x20・11.1 の命令 0x40 の和 @test(sake::guests d3dreflectedge::the_default_host_matches_windows) @kani(d3dcompiler_global_flags)
///
/// 篩型で絞らない: 語はどの値でも (知らない旗は無いのと同じ)
#[must_use]
pub const fn declared(token: u32) -> u32 {
    // 宣言の 12・13 ビット目が 0・1、16 から 18 ビット目が 4 から 6 に当たる。
    token >> 12 & 0x73
}

/// 機能レベルの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Level {
    /// 知っている版の機能レベル (D3D_FEATURE_LEVEL)。
    #[save(1)]
    Known(#[save(1)] u32),
    /// 機能レベルの無い、古い版。
    #[save(2)]
    Ancient,
    /// 知らない版。
    #[save(3)]
    Unknown,
}

/// 9.1 の機能レベル。
const LEVEL_9_1: u32 = 0x9100;
/// 9.3 の機能レベル。
const LEVEL_9_3: u32 = 0x9300;
/// 10.0 の機能レベル。
const LEVEL_10_0: u32 = 0xA000;
/// 10.1 の機能レベル。
const LEVEL_10_1: u32 = 0xA100;
/// 11.0 の機能レベル。
const LEVEL_11_0: u32 = 0xB000;
/// 11.1 の機能レベル。
const LEVEL_11_1: u32 = 0xB100;
/// SFI0 の、どの段でも UAV を使う旗。
const VIEWS_ANYWHERE: u32 = 4;
/// SFI0 の、64 個の UAV を使う旗。
const MANY_VIEWS: u32 = 8;

/// 本体の版の語 `version` の機能レベル。
///
/// # 契約
/// - 後: 段と、4 ビットずつの版の組ごとの、実機の表のとおりの答え @test(sake::guests d3dreflectedge::the_default_host_matches_windows) @kani(d3dcompiler_levels)
///
/// 篩型で絞らない: 語はどの値でも (知らない版は [`Level::Unknown`])
#[must_use]
pub const fn program_level(version: u32) -> Level {
    match (version >> 16, version & 0xFF) {
        (0..=5, 0x50 | 0x51) | (3 | 4, 0) | (0xFFF0, 0x50) => Level::Known(LEVEL_11_0),
        (0..=2 | 5 | 0xFFF0, 0x41) => Level::Known(LEVEL_10_1),
        (0..=2 | 5 | 0xFFF0, 0x40) | (2 | 5 | 0xFFF0, 0) => Level::Known(LEVEL_10_0),
        (0, 0x24) | (1, 0x23) => Level::Known(LEVEL_9_3),
        (0 | 1, 0x21) => Level::Known(LEVEL_9_1),
        (0, 0 | 0x10..=0x14 | 0x20 | 0x22 | 0x23 | 0x30) | (1, 0 | 0x10 | 0x11 | 0x20 | 0x22 | 0x30) => Level::Ancient,
        _ => Level::Unknown,
    }
}

/// 9 の代の本体の先頭の語 `token` の機能レベル。
///
/// # 契約
/// - 後: 段 (画素か頂点か、その部品) と版の組ごとの、実機の表のとおりの答え @test(sake::guests d3dreflectedge::the_default_host_matches_windows) @kani(d3dcompiler_levels)
///
/// 篩型で絞らない: 語はどの値でも (知らない版は [`Level::Unknown`])
#[must_use]
pub const fn token_level(token: u32) -> Level {
    match (token >> 16, token & 0xFFFF) {
        (0xFFFF | 0xFFFE, 0x500 | 0x501) => Level::Known(LEVEL_11_0),
        (0xFFFF | 0xFFFE, 0x401) => Level::Known(LEVEL_10_1),
        (0xFFFF | 0xFFFE, 0x400) => Level::Known(LEVEL_10_0),
        (0xFFFF | 0xFFFE | 0x4C50 | 0x4C56, 0x201) | (0xFFFF, 0x204) | (0xFFFE, 0x203) => Level::Known(LEVEL_9_3),
        (0xFFFF | 0xFFFE | 0x4C50 | 0x4C56, 0x200) => Level::Known(LEVEL_9_1),
        (0xFFFF | 0xFFFE, 0x265) => Level::Known(0x9000),
        (0xFFFF | 0xFFFE, 0 | 0x100 | 0x101 | 0x202 | 0x2FF | 0x300 | 0x3FF) | (0xFFFF, 0x102..=0x104 | 0x203) => Level::Ancient,
        _ => Level::Unknown,
    }
}

/// 機能レベルを決める、プログラムの三つの語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Claims {
    /// 版の語。
    pub version: u32,
    /// Direct3D 9 の部品の版の語。無ければ `None`。
    pub nine: Option<u32>,
    /// 使う機能の旗。
    pub features: u32,
}

/// 版の語 `version`、あれば 9 の代の本体の先頭の語 `nine`、使う機能 `features` (SFI0) からの機能レベル。
///
/// # 契約
/// - 後: 0 でない 9 の代の語があればその、無ければ版の機能レベル。機能レベルがあって、64 個の UAV を使えば 11.1、どの段でも UAV を使えば 11.0 から @test(sake::guests d3dreflectedge::the_default_host_matches_windows) @kani(d3dcompiler_levels)
///
/// 篩型で絞らない: 語はどの値でも (知らない版は [`Level::Unknown`])
#[must_use]
pub const fn level(Claims { version, nine, features }: Claims) -> Level {
    let found = match nine {
        Some(0) | None => program_level(version),
        Some(token) => token_level(token),
    };
    match found {
        Level::Known(_) if features & MANY_VIEWS != 0 => Level::Known(LEVEL_11_1),
        Level::Known(..LEVEL_11_0) if features & VIEWS_ANYWHERE != 0 => Level::Known(LEVEL_11_0),
        Level::Known(_) | Level::Ancient | Level::Unknown => found,
    }
}

/// 番号 `opcode` の命令が宣言か (本体の終わりまでの宣言の並びの中か)。
///
/// # 契約
/// - 後: 宣言か、定数の並びなら真 @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (知らない番号は宣言でない)
#[must_use]
pub const fn declares(opcode: u32) -> bool {
    matches!(opcode, CUSTOM_DATA | 0x58..=0x6A | 0x71..=0x74 | 0x8F..=0xA2 | 0xCE)
}

/// 命令の番号の数。Windows はこれ以上の番号を確かめずに表の外を読み、落ちる。
const OPCODES: u32 = 0xEC;
/// 定数の並び (次の語に長さがある)。
const CUSTOM_DATA: u32 = 0x35;
/// 全体の旗の宣言。
const GLOBAL_FLAGS: u32 = 0x6A;
/// 組の大きさの宣言。
const THREAD_GROUP: u32 = 0x9B;

/// 本体の区画 `body` の、先頭の宣言の並びを読む。
///
/// # 契約
/// - 拒む: 版の語が無いか、宣言の長さが 0 (Windows は止まらない) か、番号が [`OPCODES`] 以上 (Windows は落ちる) か、組の大きさの宣言が区画の外に出れば `None`
/// - 後: 版の語 (下の 16 ビットは 8 ビットだけ)、全ての旗の宣言の和、最後の組の大きさ。宣言でない命令か、本体の終わりで止める @kani(d3dcompiler_programs) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 中身はどの値でも (壊れた区画を拒むのが仕事)
#[must_use]
pub fn read_program(body: &Body<'_>) -> Option<Program> {
    let mut program = Program { version: body.word(0)? & 0xFFFF_00FF, ..Program::default() };
    let Some(end) = body.word(4) else { return Some(program) };
    let mut next = 2;
    while next < end {
        let Some(token) = Body::entry(crate::body::Table { at: 0, stride: 4 }, next).and_then(|at| body.word(at)) else { break };
        let opcode = token & 0x7FF;
        if opcode >= OPCODES {
            return None;
        }
        if !declares(opcode) {
            break;
        }
        let operands = Body::entry(crate::body::Table { at: 4, stride: 4 }, next)?;
        let length = if opcode == CUSTOM_DATA { body.word(operands)? } else { token >> 24 & 0x7F };
        if length == 0 {
            return None;
        }
        match opcode {
            GLOBAL_FLAGS => program.needs |= declared(token),
            THREAD_GROUP => program.group = body.words(operands)?,
            _ => {}
        }
        next = next.checked_add(length)?;
    }
    Some(program)
}
