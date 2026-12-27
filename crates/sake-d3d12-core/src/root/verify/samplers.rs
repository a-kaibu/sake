//! 静的な標本器の検査。
use super::*;

/// 静的なサンプラーの欄の検査 (見える段の後)。
///
/// # 契約
/// - 拒む: フィルター、番地の付け方 (U・V・W)、MipLODBias、MaxAnisotropy、比べ方、MinLOD、MaxLOD、旗の順の初めの誤り
/// - 後: 旗が 0 なら枠の色はどの値でもよい @test(sake::guests d3d12root::the_default_host_matches_windows)
pub(super) fn sampler_fields(sampler: &Sampler) -> Result<(), Fault> {
    if !filter_known(sampler.filter) {
        return Err(Fault::Filter);
    }
    let [u, v, w] = sampler.address;
    for (mode, axis) in [(u, Axis::U), (v, Axis::V), (w, Axis::W)] {
        if !(1..=5).contains(&mode) {
            return Err(Fault::Address(axis));
        }
    }
    if !(BIAS_LEAST..=BIAS_MOST).contains(&f32::from_bits(sampler.bias)) {
        return Err(Fault::Bias(sampler.bias));
    }
    if sampler.anisotropy > ANISOTROPY_MOST {
        return Err(Fault::Anisotropy(sampler.anisotropy));
    }
    if sampler.filter & FILTER_REDUCTION == FILTER_COMPARISON && !(1..=8).contains(&sampler.comparison) {
        return Err(Fault::Comparison);
    }
    if f32::from_bits(sampler.min_lod).is_nan() {
        return Err(Fault::MinLod(sampler.min_lod));
    }
    if f32::from_bits(sampler.max_lod).is_nan() {
        return Err(Fault::MaxLod(sampler.max_lod));
    }
    sampler_flags(sampler)
}

/// サンプラーの旗の検査。
///
/// # 契約
/// - 拒む: 旗があれば、知らない旗、知らない枠の色、整数の枠の色の旗と小数の色。正規化しない座標なら、フィルター、LOD、番地の付け方の順の初めの誤り
/// - 後: 旗が 0 なら何も見ない @test(sake::guests d3d12root::the_default_host_matches_windows)
pub(super) fn sampler_flags(sampler: &Sampler) -> Result<(), Fault> {
    let flags = sampler.flags;
    if flags == 0 {
        return Ok(());
    }
    if flags & !(UINT_BORDER | UNNORMALIZED) != 0 {
        return Err(Fault::SamplerFlags);
    }
    if sampler.border > 4 {
        return Err(Fault::Border);
    }
    if flags & UINT_BORDER != 0 && !matches!(sampler.border, 0 | 3 | 4) {
        return Err(Fault::BorderFloat);
    }
    if flags & UNNORMALIZED == 0 {
        return Ok(());
    }
    if !filter_unnormalized(sampler.filter) {
        return Err(Fault::UnnormalizedFilter);
    }
    for lod in [sampler.min_lod, sampler.max_lod, sampler.bias] {
        if f32::from_bits(lod) != 0.0 {
            return Err(Fault::UnnormalizedLod);
        }
    }
    let [u, v, _] = sampler.address;
    for (mode, axis) in [(u, Axis::U), (v, Axis::V)] {
        if !matches!(mode, 3 | 4) {
            return Err(Fault::UnnormalizedAddress(axis));
        }
    }
    Ok(())
}

/// 知っているフィルターか。
///
/// # 契約
/// - 後: 縮小・拡大・ミップの点と線形の八つか ANISOTROPIC に、還元の種類を足した 36 の値なら真 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_filters_are_the_thirty_six)
pub(in crate::root) const fn filter_known(filter: u32) -> bool {
    let base = filter & !FILTER_REDUCTION;
    base & !FILTER_LINEAR == 0 || base == FILTER_ANISOTROPIC
}

/// 正規化しない座標に使えるフィルターか (縮小と拡大が同じで、ミップは点で、比べない)。
///
/// # 契約
/// - 後: 0・0x14 と、それに最小・最大の還元を足した六つなら真 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_filters_are_the_thirty_six)
pub(in crate::root) const fn filter_unnormalized(filter: u32) -> bool {
    matches!(filter & !FILTER_REDUCTION, 0 | FILTER_MIN_MAG) && filter & FILTER_REDUCTION != FILTER_COMPARISON
}

/// 重なりの相手を見る順 (小さい方が先)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::root) enum Turn {
    /// 自分と同じ段。
    Own,
    /// 他の段 (番号の順)。
    Other(Stage),
}

/// 登録 `new` を足す。
///
/// # 契約
/// - 拒む: 前の登録とぶつかれば [`Fault::Overlap`]。ぶつかる相手がいくつもあれば、段の順 ([`meets`]) で初め、同じ段では小さい登録の方
/// - 後: `bound` のどの二つもぶつからないまま `new` を足した @test(sake::guests d3d12root::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Binding>, Binding) -> Result<(), Fault>)]
pub(super) fn bind(bound: &mut Vec<Binding>, new: Binding) -> Result<(), Fault> {
    let mut hit: Option<(Turn, Binding)> = None;
    for old in bound.iter() {
        let Some(turn) = meets(&new, old) else { continue };
        let earlier = match hit {
            Some((best, found)) => (turn, old.first) < (best, found.first),
            None => true,
        };
        if earlier {
            hit = Some((turn, *old));
        }
    }
    if let Some((_, old)) = hit {
        return Err(Fault::Overlap(new, old));
    }
    bound.push(new);
    Ok(())
}

/// 二つの登録がぶつかるとき、相手の段を見る順。
///
/// # 契約
/// - 拒む: 族か空間が違う、区間が離れている、どちらも ALL でない違う段なら `None`
/// - 後: 新しい方が ALL なら ALL から段の番号の順。他は自分の段、ALL の順 @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_overlap_is_symmetric)
pub(in crate::root) fn meets(new: &Binding, old: &Binding) -> Option<Turn> {
    if new.class != old.class || new.space != old.space || new.first > old.last || old.first > new.last {
        return None;
    }
    if old.stage == new.stage {
        return Some(Turn::Own);
    }
    if new.stage == Stage::All || old.stage == Stage::All { Some(Turn::Other(old.stage)) } else { None }
}
