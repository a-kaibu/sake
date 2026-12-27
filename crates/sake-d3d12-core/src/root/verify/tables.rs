//! 引数と記述子の表の検査。
use super::*;

/// 根の旗の検査。
///
/// # 契約
/// - 拒む: 知らない旗。局所の署名の旗と他の旗
/// - 後: 局所の署名か @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_root_flags_follow_the_masks)
pub(in crate::root) const fn root_flags(flags: u32) -> Result<bool, Fault> {
    if flags & ROOT_FLAGS_REFUSED != 0 {
        return Err(Fault::RootFlags(flags));
    }
    if flags & LOCAL != 0 && flags != LOCAL {
        return Err(Fault::LocalCombined(flags));
    }
    Ok(flags == LOCAL)
}

/// 見える段の検査。
///
/// # 契約
/// - 拒む: 7 (MESH) より大きい段。局所の署名の ALL でない段
/// - 後: 番号の段 @test(sake::guests d3d12root::the_default_host_matches_windows)
pub(super) const fn visible(visibility: u32, local: bool, place: Place) -> Result<Stage, Fault> {
    match Stage::of(visibility) {
        None => Err(Fault::Visibility(visibility, place)),
        Some(Stage::All) => Ok(Stage::All),
        Some(_) if local => Err(Fault::LocalVisibility(visibility, place)),
        Some(stage) => Ok(stage),
    }
}

/// 段 `stage` に見えるパラメーター `body` (番号 `number`) の検査と登録。
///
/// # 契約
/// - 拒む: 旗の誤り、表の誤り、登録の重なり
/// - 後: 結びつける登録を `bound` に足した。語の数が 0 の定数は知らせ @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 失敗: 変えうる bound — 表の途中の範囲まで足している
#[flux_rs::spec(fn(&Body, Stage, u32, &mut Vec<Binding>) -> Result<Option<Warning>, Fault>)]
pub(super) fn parameter_binds(body: &Body, stage: Stage, number: u32, bound: &mut Vec<Binding>) -> Result<Option<Warning>, Fault> {
    match body {
        Body::Constants { reg, space, count } => {
            bind(bound, Binding { class: Class::Cbv, space: *space, stage, first: *reg, last: *reg, place: Place::Parameter(number) })?;
            Ok(if *count == 0 { Some(Warning::NoConstants) } else { None })
        }
        Body::Descriptor { kind, reg, space, flags } => {
            descriptor_flags(*flags)?;
            bind(bound, Binding { class: kind.class(), space: *space, stage, first: *reg, last: *reg, place: Place::Parameter(number) })?;
            Ok(None)
        }
        Body::Table(ranges) => {
            table(ranges, number)?;
            for (slot, range) in (0u32..).zip(ranges) {
                range_flags(range.kind, range.flags)?;
                let place = Place::Slot { parameter: number, slot };
                let class = range_class(range.kind).ok_or(Fault::RangeType(range.kind, place))?;
                let last = if range.count == UNBOUNDED { u32::MAX } else { range.base.saturating_add(range.count.saturating_sub(1)) };
                bind(bound, Binding { class, space: range.space, stage, first: range.base, last, place })?;
            }
            Ok(None)
        }
    }
}

/// 根の記述子の旗の検査。
///
/// # 契約
/// - 拒む: DATA_* の他の旗。二つ以上の DATA_*
/// - 後: 旗は 0 か DATA_* の一つ @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_descriptor_flags_take_one_data_flag)
pub(in crate::root) const fn descriptor_flags(flags: u32) -> Result<(), Fault> {
    if flags & !DATA != 0 {
        return Err(Fault::DescriptorFlags(flags));
    }
    if (flags & DATA).count_ones() > 1 {
        return Err(Fault::DescriptorData(flags));
    }
    Ok(())
}

/// 範囲の旗の検査。
///
/// # 契約
/// - 拒む: 知らない旗、DESCRIPTORS_* の二つ。サンプラーの範囲は DATA_* と境の検査の旗。他の範囲は二つ以上の DATA_* と、DESCRIPTORS_VOLATILE に DATA_STATIC を足した旗
/// - 後: サンプラーの範囲の旗は 0 か DESCRIPTORS_VOLATILE @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_range_flags_follow_the_kind)
pub(in crate::root) const fn range_flags(kind: u32, flags: u32) -> Result<(), Fault> {
    if flags & !(DESCRIPTORS_VOLATILE | DATA | BOUNDS_CHECKS) != 0 {
        return Err(Fault::RangeFlags(flags));
    }
    if flags & DESCRIPTORS_VOLATILE != 0 && flags & BOUNDS_CHECKS != 0 {
        return Err(Fault::RangeDescriptors(flags));
    }
    if kind == RANGE_SAMPLER {
        if flags & DATA != 0 {
            return Err(Fault::SamplerRangeData(flags));
        }
        if flags & BOUNDS_CHECKS != 0 {
            return Err(Fault::SamplerRangeBounds(flags));
        }
        return Ok(());
    }
    if (flags & DATA).count_ones() > 1 {
        return Err(Fault::RangeData(flags));
    }
    if flags & DESCRIPTORS_VOLATILE != 0 && flags & DATA_STATIC != 0 {
        return Err(Fault::RangeVolatileStatic(flags));
    }
    Ok(())
}

/// 範囲の種類の族。
///
/// # 契約
/// - 拒む: SRV・UAV・CBV・SAMPLER (0〜3) でなければ `None`
/// - 後: 種類の族 @test(sake::guests d3d12root::the_default_host_matches_windows)
pub(super) const fn range_class(kind: u32) -> Option<Class> {
    match kind {
        0 => Some(Class::Srv),
        1 => Some(Class::Uav),
        2 => Some(Class::Cbv),
        RANGE_SAMPLER => Some(Class::Sampler),
        _ => None,
    }
}

/// 表の中で、次の範囲を続ける位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::root) enum Next {
    /// この位置から (終わりの登録の次まで動くので 33 ビット)。
    At(u64),
    /// 数の無い範囲の後 (続けられない)。
    Nowhere,
}

/// 表 (パラメーターの番号 `parameter`) の検査。
///
/// # 契約
/// - 拒む: 範囲の順に、知らない種類、サンプラーと他の混ざり、0 個、数の無い範囲の後に続ける範囲、登録と位置の溢れ
/// - 後: どの範囲の登録も 32 ビットに収まる @test(sake::guests d3d12root::the_default_host_matches_windows)
pub(super) fn table(ranges: &[Range], parameter: u32) -> Result<(), Fault> {
    let (mut samplers, mut others) = (false, false);
    let mut next = Next::At(0);
    for (slot, range) in (0u32..).zip(ranges) {
        let place = Place::Slot { parameter, slot };
        match range_class(range.kind) {
            Some(Class::Sampler) => samplers = true,
            Some(Class::Srv | Class::Uav | Class::Cbv) => others = true,
            None => return Err(Fault::RangeType(range.kind, place)),
        }
        if samplers && others {
            return Err(Fault::Mixed(parameter));
        }
        next = placed(range, next, place)?;
    }
    Ok(())
}

/// 位置 `next` の後に範囲 `range` を置いた次の位置。
///
/// # 契約
/// - 拒む: 0 個、数の無い範囲の後に続ける範囲、数のある範囲の登録か位置の溢れ
/// - 後: 数のある範囲は自分の位置に数を足した次。数の無い範囲の後は続けられない @test(sake::guests d3d12root::the_default_host_matches_windows) @kani(d3d12_ranges_stay_in_the_registers)
pub(in crate::root) fn placed(range: &Range, next: Next, place: Place) -> Result<Next, Fault> {
    if range.count == 0 {
        return Err(Fault::NoDescriptors(place));
    }
    let start = match next {
        _ if range.offset != APPEND => u64::from(range.offset),
        Next::At(at) => at,
        Next::Nowhere => return Err(Fault::AppendUnbounded(place)),
    };
    if range.count == UNBOUNDED {
        return Ok(Next::Nowhere);
    }
    if range.base.checked_add(range.count.saturating_sub(1)).is_none() {
        return Err(Fault::RegisterOverflow(range.base, range.count, place));
    }
    let end = start.saturating_add(u64::from(range.count));
    if end > END {
        return Err(Fault::OffsetOverflow(place));
    }
    Ok(Next::At(end))
}
