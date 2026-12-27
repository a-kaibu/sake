//! 成分の選び方。
use super::*;

/// 引数を変える手間。小さいほど近い。
///
/// # 契約
/// - 後: 引数を変える手間。小さいほど近い @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Type, &Type) -> u32)]
pub(super) fn distance(from: &Type, to: &Type) -> u32 {
    if from.kind == to.kind {
        return 0;
    }
    let (Some(own), Some(wanted)) = (from.as_number(), to.as_number()) else { return 1 };
    let mut cost = 0_u32;
    if own.scalar != wanted.scalar {
        cost = cost.saturating_add(if own.scalar.floating() == wanted.scalar.floating() { 1 } else { 2 });
    }
    if own.shape != wanted.shape {
        cost = cost.saturating_add(if own.shape.size() > wanted.shape.size() { 8 } else { 4 });
    }
    cost
}

/// 添え字に要る数の個数。添え字を持たない物なら無い。
///
/// # 契約
/// - 拒む: 添え字を持たない物なら `None`
/// - 後: 添え字に要る数の個数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Class) -> Option<u8>)]
pub(super) const fn axes(class: Class) -> Option<u8> {
    Some(match class {
        Class::Buffer
        | Class::RwBuffer
        | Class::RovBuffer
        | Class::Structured
        | Class::RwStructured
        | Class::RovStructured
        | Class::Texture1
        | Class::RwTexture1
        | Class::RovTexture1
        | Class::InputPatch
        | Class::OutputPatch => 1,
        Class::Texture1Array
        | Class::RwTexture1Array
        | Class::RovTexture1Array
        | Class::Texture2
        | Class::RwTexture2
        | Class::RovTexture2
        | Class::Texture2Ms => 2,
        Class::Texture2Array
        | Class::RwTexture2Array
        | Class::RovTexture2Array
        | Class::Texture2MsArray
        | Class::Texture3
        | Class::RwTexture3
        | Class::RovTexture3 => 3,
        Class::Bytes
        | Class::Append
        | Class::Consume
        | Class::RwBytes
        | Class::RovBytes
        | Class::Cube
        | Class::CubeArray
        | Class::Texture
        | Class::Sampler
        | Class::Comparison
        | Class::Sampler1
        | Class::Sampler2
        | Class::Sampler3
        | Class::SamplerCube
        | Class::Points
        | Class::Lines
        | Class::Triangles
        | Class::Blend
        | Class::Depth
        | Class::Raster
        | Class::Vertex
        | Class::Pixel
        | Class::Geometry
        | Class::Hull
        | Class::Domain
        | Class::Compute
        | Class::Target
        | Class::DepthView
        | Class::StateBlock => return None,
    })
}

/// 並びの要素の名前。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 並びの要素の名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[u8], u8) -> Option<Vec<u8>>)]
pub(super) fn swizzle(name: &[u8], count: u8) -> Option<Vec<u8>> {
    if name.is_empty() || name.len() > 4 {
        return None;
    }
    [b"xyzw", b"rgba"].iter().find_map(|set| {
        let found: Option<Vec<u8>> =
            name.iter().map(|byte| set.iter().position(|own| own == byte).and_then(|at| u8::try_from(at).ok())).collect();
        found.filter(|all| all.iter().all(|at| *at < count))
    })
}

/// 行列の要素の名前。`_m00` か `_11` の並び。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 行列の要素の名前。`_m00` か `_11` の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[u8], u8, u8) -> Option<Vec<u8>>)]
pub(super) fn cells(name: &[u8], rows: u8, columns: u8) -> Option<Vec<u8>> {
    let zero = name.get(1) == Some(&b'm');
    let (width, first) = if zero { (4, b'0') } else { (3, b'1') };
    if name.is_empty() || !name.len().is_multiple_of(width) || name.len() > width.saturating_mul(4) {
        return None;
    }
    name.chunks(width)
        .map(|part| {
            let digits = match part {
                [b'_', b'm', row, column] if zero => (*row, *column),
                [b'_', row, column] => (*row, *column),
                _ => return None,
            };
            let (row, column) = (digits.0.checked_sub(first)?, digits.1.checked_sub(first)?);
            (row < rows && column < columns).then(|| row.saturating_mul(4).saturating_add(column))
        })
        .collect()
}
