//! vs_3_0 の命令の書く先と述語 (Windows 実機 guest/d3d9sm3flow.golden)。

use super::super::{Fault, Stage};
use super::super::registers::{File, Register, Target};
use super::flow::COUNTER;
use super::{PREDICATED, SETP};

/// 命令の書く先の語まで。
pub(super) struct Head<'words> {
    pub(super) target: Target,
    /// 述語の誤り。述語が無ければ無い。
    pub(super) predicate: Option<Vec<Fault>>,
    /// 書く先が o[aL] か。
    pub(super) indexed: bool,
    /// aL の相対の印を除いた書く先の語。
    pub(super) token: u32,
    /// 残りの元の語。
    pub(super) rest: &'words [u32],
}

/// 命令の語 `head` の、書く先の語 `word` と後に続く `rest` を読む。
///
/// # 契約
/// - 拒む: 測っていない書く先か述語なら `None`
/// - 後: 書く先と述語と残り @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
pub(super) fn head_words(head: u32, word: u32, mut rest: &[u32]) -> Option<Head<'_>> {
        // o[aL] の書く先は、後に aL の語が続く。
        let indexed = word & 0x2000 != 0;
        let token = if indexed {
            let (&by, left) = rest.split_first()?;
            rest = left;
            (by == COUNTER).then_some(())?;
            word & !0x2000
        } else {
            word
        };
        let (target, predicate) = if head & 0xFFFF == SETP {
            (predicate_target(token)?, None)
        } else {
            (Target::from_word(token).filter(|_| token & 0x0040_0000 == 0)?, None::<Vec<Fault>>)
        };
        let predicate = if head & PREDICATED == 0 {
            predicate
        } else {
            let (&by, left) = rest.split_first()?;
            rest = left;
            Some(predicated(Stage::Vertex, by)?)
        };
    Some(Head { target, predicate, indexed, token, rest })
}

/// setp の書く先の語 `word`。p0 でなければ書く先の誤りを [`predicate_write`] が返すので、ここでは形だけを読む。
///
/// # 契約
/// - 拒む: p0 でも一時レジスタでもなければ `None`
/// - 後: 書く先 @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
pub(super) fn predicate_target(word: u32) -> Option<Target> {
    let mask = word >> 16 & 0xF;
    if word & 0xFFF0_FFFF == PREDICATE && mask != 0 {
        return Some(Target { register: Register { file: File::Temp, index: u32::MAX }, mask, saturate: false });
    }
    Target::from_word(word).filter(|target| target.register.file == File::Temp && !target.saturate)
}

/// setp の書く先の誤り。
pub(super) fn predicate_write(stage: Stage, word: u32) -> Vec<Fault> {
    if word & 0xFFF0_FFFF == PREDICATE {
        return Vec::new();
    }
    vec![Fault::new(stage.pick(0x2D0, 0x2CA), "The setp instruction must write to the predicate register.".to_owned())]
}

/// 命令の述語の語 `word` の誤り。
///
/// # 契約
/// - 拒む: p0 でないか、そのままか ! の外の修飾なら `None`
/// - 後: 入れ替えが一つの成分でも .xyzw でもなければその誤り @test(sake::guests d3d9sm3flow::the_default_host_matches_windows)
pub(super) fn predicated(stage: Stage, word: u32) -> Option<Vec<Fault>> {
    if word & 0xF000_FFFF != PREDICATE || !matches!(word >> 24 & 0xF, 0 | 13) {
        return None;
    }
    if matches!(word >> 16 & 0xFF, 0x00 | 0x55 | 0xAA | 0xFF | 0xE4) {
        return Some(Vec::new());
    }
    Some(vec![Fault::new(stage.pick(0x2A5, 0x29B), "Source predicate p0 must use one of the following swizzles: .x | .y | .z | .w | .xyzw (same as swizzle not present)".to_owned())])
}

/// p0 の語 (入れ替えと修飾を除く)。
const PREDICATE: u32 = 0xB000_1000;
