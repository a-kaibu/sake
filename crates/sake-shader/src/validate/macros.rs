//! いくつかの命令に開く命令の検査。

use super::*;

/// 相対の番地の語 a0.x。
const ADDRESS_X: u32 = 0xB000_0000;

/// 相対の番地の語 `word` は a0 の一つの成分を並べたものか。
///
/// # 契約
/// - 後: a0.x・a0.y・a0.z・a0.w の語なら真 @test(the_address_word_names_one_component) @kani(d3d9_address_component)
pub(super) const fn address_component(word: u32) -> bool {
    matches!(word ^ ADDRESS_X, 0 | 0x0055_0000 | 0x00AA_0000 | 0x00FF_0000)
}

/// lrp。
pub(super) const LRP: u32 = 0x12;

/// pow。
pub(super) const POW: u32 = 0x20;

/// crs。
pub(super) const CRS: u32 = 0x21;

/// nrm。
pub(super) const NRM: u32 = 0x24;

/// 段ごとに違う、幾つかの枠を使う命令の誤りの番号。
#[derive(Clone, Copy, Debug)]
pub(super) struct MacroIds {
    /// lrp の書く先が一つ目か三つ目の元。
    pub(super) lrp: u32,
    /// pow の書く先が二つ目の元。
    pub(super) pow: u32,
    /// nrm の書く先が元。
    pub(super) nrm: u32,
    /// nrm の書く成分。
    pub(super) nrm_mask: u32,
    /// crs の書く先が元。
    pub(super) crs: u32,
    /// crs の書く成分。
    pub(super) crs_mask: u32,
}

/// 幾つかの枠を使う命令 `opcode` の、書く先 `target` と元 `sources` の誤り (決まりごと)。
///
/// # 契約
/// - 後: 書く先が読む元と同じ一時レジスタの誤りと、書く成分の誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
pub(super) fn macro_faults(ids: MacroIds, opcode: u32, target: Target, sources: &[Source]) -> [Vec<Fault>; 2] {
    let same = |at: usize| target.register.file == File::Temp && sources.get(at).is_some_and(|source| source.register == target.register);
    let fault = |broken: bool, id: u32, text: &str| if broken { vec![Fault::new(id, text.to_owned())] } else { Vec::new() };
    match opcode {
        LRP => [fault(same(0) || same(2), ids.lrp, "Dest register for LRP cannot be the same as first or third source register."), Vec::new()],
        POW => [fault(same(1), ids.pow, "Dest register for POW cannot be the same as second source register."), Vec::new()],
        NRM => [
            fault(same(0), ids.nrm, "Src and dest registers for NRM cannot be the same."),
            fault(!matches!(target.mask, 7 | 15), ids.nrm_mask, "Dest writemask for NRM must be .xyzw (default) or .xyz (or equivalent rgba notation)"),
        ],
        CRS => [
            fault(same(0) || same(1), ids.crs, "Dest register for CRS cannot be the same as a source register."),
            fault(target.mask & 8 != 0, ids.crs_mask, "Write mask for CRS must be one of: .x | .y | .z | .xy | .xz | .yz | .xyz (or rgba equivalent)"),
        ],
        _ => [Vec::new(), Vec::new()],
    }
}

/// 元の列 `sources` のうち、種類が `picked` に合う違うレジスタの数。
///
/// # 契約
/// - 後: 重なりを除いた数 @test(sake::guests d3d9rule::the_default_host_matches_windows)
pub(super) fn distinct<F: Fn(File) -> bool>(sources: &[Source], picked: F) -> usize {
    let mut seen: Vec<Register> = Vec::new();
    for source in sources {
        if picked(source.register.file) && !seen.contains(&source.register) {
            seen.push(source.register);
        }
    }
    seen.len()
}
