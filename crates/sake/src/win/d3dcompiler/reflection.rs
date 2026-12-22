//! シェーダーの入れ物から D3DReflect の答えになる値を全て読む。ゲストのメモリには触れない。

use crate::guest::len32;

use super::body::{Body, Place};
use super::container::Container;
use super::part::Tag;
use super::program::{Level, Program, level, read_program};
use super::resources::{Resources, read_resources};
use super::signature::{Parameter, holds, read_signature};

/// 入力の署名 (先のものほど優先。部品を取り出す関数とは逆に、古い版を先に選ぶ)。
const INPUTS: &[Tag] = &[*b"ISGN", *b"ISG1"];
/// 出力の署名。
const OUTPUTS: &[Tag] = &[*b"OSGN", *b"OSG5", *b"OSG1"];
/// パッチの定数の署名。
pub(super) const PATCHES: &[Tag] = &[*b"PCSG", *b"PSG1"];
/// 本体。
pub(super) const PROGRAMS: &[Tag] = &[*b"SHEX", *b"SHDR"];
/// 画素シェーダーの段。
const PIXEL: u32 = 0;
/// SFI0 の語のうち、要る機能として答えるビット。
const FEATURES: u32 = 0x3FFD;

/// 読めない入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unread {
    /// 本体か署名の区画が無いか、統計か署名の区画の大きさが違う。Windows は E_INVALIDARG で断る。
    Missing,
    /// 区画の中の位置が区画の外を指す。Windows は確かめずに読む。
    Broken,
}

/// 命令の統計 (STAT の語。区画に無い語は 0)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Statistics([u32; 37]);

/// 統計の区画が無いシェーダーの統計。
const NO_STATISTICS: Statistics = Statistics([0; 37]);

/// 読んだシェーダー。
#[derive(Debug)]
pub(super) struct Reflection {
    /// 本体の値。
    pub(super) program: Program,
    /// D3D11_SHADER_DESC の語 (作り手の名前の番地は 0)。
    words: [u32; 38],
    /// 機能レベル。
    pub(super) level: Level,
    /// 要る機能 (D3D_SHADER_REQUIRES)。
    pub(super) needs: u32,
    /// 命令の統計。
    pub(super) statistics: Statistics,
    /// 定数バッファと割り当て。反映の情報が無ければ `None`。
    pub(super) resources: Option<Resources>,
    /// 入力・出力・パッチの定数の署名。
    pub(super) signatures: [Vec<Parameter>; 3],
}

impl Statistics {
    /// 語 `words` の統計。
    ///
    /// # 契約
    /// - 後: 渡されたとおりの統計
    ///
    /// 篩型で絞らない: 語はどの値でも
    #[cfg(kani)]
    #[flux_rs::spec(fn([u32; _]) -> Self)]
    pub(super) const fn of(words: [u32; 37]) -> Self {
        Self(words)
    }

    /// 統計の区画 `body` を読む。
    ///
    /// # 契約
    /// - 拒む: 28・29・37 語でなければ `None`
    /// - 後: 区画の語と、足りない所の 0 @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはどの値でも (違う大きさを拒むのが仕事)
    #[flux_rs::spec(fn(&Body) -> Option<Self>)]
    fn read(body: &Body<'_>) -> Option<Self> {
        let mut words = [0; 37];
        match body.size() {
            112 => words[..28].copy_from_slice(&body.words::<28>(0)?),
            116 => words[..29].copy_from_slice(&body.words::<29>(0)?),
            148 => words = body.words(0)?,
            _ => return None,
        }
        Some(Self(words))
    }

    /// D3D11_SHADER_DESC の InstructionCount から後の 31 語。`patches` はパッチの定数の数。
    ///
    /// # 契約
    /// - 後: 並べ直した語 @test(sake::guests d3dreflectedge::the_default_host_matches_windows) @kani(d3dcompiler_statistics_order)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べ直すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> [u32; _])]
    pub(super) const fn described(&self, patches: u32) -> [u32; 31] {
        let word = &self.0;
        [
            word[0], word[1], word[10], word[2], word[3], word[14], word[15], word[16], word[17], word[18], word[4], word[5], word[6], word[7], word[8], word[9],
            word[11], word[12], word[13], word[24], word[25], word[23], patches, word[29], word[30], word[31], word[32], word[33], word[34], word[35], word[36],
        ]
    }

    /// 移す命令・選んで移す命令・型を変える命令・ビットの命令・ジオメトリシェーダーの入力の形・標本ごとに走るか。
    ///
    /// # 契約
    /// - 後: 方法の順の語 @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(&Self) -> [u32; _])]
    pub(super) const fn counts(&self) -> [u32; 6] {
        let word = &self.0;
        [word[19], word[20], word[21], word[22], word[23], word[28]]
    }
}

impl Statistics {
    /// 命令の数。
    ///
    /// # 契約
    /// - 後: 先頭の語 @test(sake::guests d3dasmhead::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(super) const fn slots(&self) -> u32 {
        self.0[0]
    }

    /// 標本ごとに走るか・制御点の数・テッセレーションの出力の図形・分け方・領域。
    ///
    /// # 契約
    /// - 後: 逆アセンブルの見出しの順の語 @test(sake::guests d3dasmhead::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 語はどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(&Self) -> [u32; _])]
    pub(super) const fn shape(&self) -> [u32; 5] {
        let word = &self.0;
        [word[28], word[30], word[31], word[32], word[33]]
    }
}

impl Reflection {
    /// 入れ物 `container` を読む。
    ///
    /// # 契約
    /// - 拒む: 要る区画が無いか大きさが違えば [`Unread::Missing`]、区画の外を指せば [`Unread::Broken`]
    /// - 後: 区画のとおりの値 @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 入れ物は確かめたもので、区画の中身はどの値でも
    #[flux_rs::spec(fn(&Container) -> Result<Self, Unread>)]
    pub(super) fn read(container: &Container) -> Result<Self, Unread> {
        let find = |wanted: &[Tag]| container.find(wanted).map(|chunk| (chunk.tag, container.body(chunk)));
        let onward = |wanted: &[Tag]| container.find(wanted).map(|chunk| (chunk.tag, container.onward(chunk)));
        let (Some((_, body)), Some(input), Some(output)) = (find(PROGRAMS), onward(INPUTS), onward(OUTPUTS)) else { return Err(Unread::Missing) };
        let program = read_program(&body).ok_or(Unread::Broken)?;
        let pixel = program.version >> 16 == PIXEL;
        let mut signatures = [Vec::new(), Vec::new(), Vec::new()];
        for (read, found) in signatures.iter_mut().zip([Some(input), Some(output), onward(PATCHES)]) {
            if let Some((tag, body)) = found {
                if !body.word(0).is_some_and(|count| holds(count, tag, body.size())) {
                    return Err(Unread::Missing);
                }
                *read = read_signature(&body, tag, pixel).ok_or(Unread::Broken)?;
            }
        }
        let statistics = match find(&[*b"STAT"]) {
            Some((_, body)) => Statistics::read(&body).ok_or(Unread::Missing)?,
            None => NO_STATISTICS,
        };
        let resources = match find(&[*b"RDEF"]) {
            Some((_, body)) => Some(read_resources(&body).ok_or(Unread::Broken)?),
            None => None,
        };
        let features = match find(&[*b"SFI0"]) {
            Some((_, body)) => body.word(0).ok_or(Unread::Broken)?,
            None => 0,
        };
        let nine = match find(&[*b"Aon9"]) {
            Some((_, body)) => Some(body.word(12).and_then(|at| body.word(at)).ok_or(Unread::Broken)?),
            None => None,
        };
        let lengths = match &resources {
            Some(found) => [found.buffers.len(), found.bindings.len()],
            None => [0, 0],
        };
        let [inputs, outputs, patches] = signatures.each_ref().map(Vec::len);
        let mut words = [0; 38];
        words[0] = program.version;
        words[2] = resources.as_ref().map_or(0, |found| found.flags);
        for (word, length) in words[3..7].iter_mut().zip([lengths[0], lengths[1], inputs, outputs]) {
            *word = len32(length).ok_or(Unread::Broken)?;
        }
        words[7..].copy_from_slice(&statistics.described(len32(patches).ok_or(Unread::Broken)?));
        Ok(Self { words, level: level(program.version, nine, features), needs: program.needs | features & FEATURES, program, statistics, resources, signatures })
    }

    /// D3D11_SHADER_DESC。作り手の名前は、入れ物の写しの先頭 `block` からの番地。
    ///
    /// # 契約
    /// - 後: 38 語の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (足すだけ)
    #[flux_rs::spec(fn(&Self, u32) -> [u32; _])]
    pub(super) fn described(&self, block: u32) -> [u32; 38] {
        let mut words = self.words;
        words[1] = address(block, self.resources.as_ref().and_then(|found| found.creator));
        words
    }
}

/// 入れ物の写しの先頭 `block` からの、`place` の番地。
///
/// # 契約
/// - 後: 位置が無ければ NULL @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (足すだけ)
#[flux_rs::spec(fn(u32, Option<Place>) -> u32)]
pub(super) const fn address(block: u32, place: Option<Place>) -> u32 {
    match place {
        Some(Place(offset)) => block.wrapping_add(offset),
        None => 0,
    }
}
