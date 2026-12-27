//! 宣言の区画を書く。
use super::*;

/// 宣言の語。
///
/// # 契約
/// - 後: 宣言の語 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Lowered, &[Thing], &Blocks, u32) -> Vec<u32>)]
pub(in crate::lower::output) fn declared(own: &Lowered<'_>, things: &[Thing], blocks: &Blocks, temps: u32) -> Vec<u32> {
    let early = if own.early { 1 << 13 } else { 0 };
    let mut words = if (own.ask.target.major, own.ask.target.minor) > (4, 0) { vec![0x0100_086a | early] } else { Vec::new() };
    if !own.table.is_empty() {
        let rows = short(own.table.len());
        words.extend([0x0000_1835, rows.saturating_mul(4).saturating_add(2)]);
        words.extend(own.table.iter().flatten());
    }
    for &(_, slot, size, moved) in blocks {
        words.extend([0x0400_0059 | if moved { 1 << 11 } else { 0 }, 0x0020_8e46, slot, size]);
    }
    for thing in things {
        match dimensions(thing.object.class) {
            None => words.extend([0x0300_005a | if thing.object.class == Class::Comparison { 1 << 11 } else { 0 }, 0x0010_6000, thing.slot]),
            Some((dimension, _)) => {
                let samples = match thing.object.class {
                    Class::Texture2Ms | Class::Texture2MsArray => thing.object.count.absent(Absent::Omitted, 0),
                    Class::Buffer | Class::Bytes | Class::Structured | Class::Append | Class::Consume | Class::RwBuffer | Class::RwBytes | Class::RwStructured | Class::Texture1 | Class::Texture1Array | Class::Texture2 | Class::Texture2Array | Class::Texture3 | Class::Cube | Class::CubeArray | Class::RwTexture1 | Class::RwTexture1Array | Class::RwTexture2 | Class::RwTexture2Array | Class::RwTexture3 | Class::RovBuffer | Class::RovBytes | Class::RovStructured | Class::RovTexture1 | Class::RovTexture1Array | Class::RovTexture2 | Class::RovTexture2Array | Class::RovTexture3 | Class::Texture | Class::Sampler | Class::Comparison | Class::Sampler1 | Class::Sampler2 | Class::Sampler3 | Class::SamplerCube | Class::InputPatch | Class::OutputPatch | Class::Points | Class::Lines | Class::Triangles | Class::Blend | Class::Depth | Class::Raster | Class::Vertex | Class::Pixel | Class::Geometry | Class::Hull | Class::Domain | Class::Compute | Class::Target | Class::DepthView | Class::StateBlock => 0,
                };
                let (returns, _) = returned(&thing.object);
                words.extend([0x0400_0058 | (dimension << 11) | (samples << 16), 0x0010_7000, thing.slot, returns.saturating_mul(0x1111)]);
            }
        }
    }
    let pixel = own.ask.target.stage == Stage::Pixel;
    let ordered = |rows: &[Element]| -> Vec<Element> {
        let mut all = rows.to_vec();
        all.sort_by_key(|own| (own.register.absent(Absent::Omitted, u32::MAX), own.first));
        all
    };
    for row in ordered(&own.inputs).iter().filter(|row| row.used != 0) {
        let register = row.register.absent(Absent::Omitted, 0);
        let operand = 0x0010_1002 | (u32::from(row.used) << 4);
        let mode = if pixel { row.mode << 11 } else { 0 };
        match (row.role, pixel) {
            (Role::Special(kind), _) => words.extend([0x0200_005f, (kind << 12) | 1]),
            (Role::Plain | Role::Color, true) => words.extend([0x0300_0062 | mode, operand, register]),
            (Role::Plain | Role::Color, false) => words.extend([0x0300_005f, operand, register]),
            (Role::Named(system), _) => {
                let made = matches!(system, 6..=10);
                let head = match (made, pixel) {
                    (true, true) => 0x0400_0063,
                    (false, true) => 0x0400_0064,
                    (true, false) => 0x0400_0060,
                    (false, false) => 0x0400_0061,
                };
                words.extend([head | mode, operand, register, system]);
            }
        }
    }
    for row in ordered(&own.outputs).iter().filter(|row| row.used != 0) {
        let operand = 0x0010_2002 | (u32::from(row.used) << 4);
        let register = row.register.absent(Absent::Omitted, 0);
        match row.role {
            Role::Special(kind) => words.extend([0x0200_0065, (kind << 12) | 1]),
            Role::Plain | Role::Color => words.extend([0x0300_0065, operand, register]),
            Role::Named(system) => words.extend([0x0400_0067, operand, register, system]),
        }
    }
    if temps > 0 {
        words.extend([0x0200_0068, temps]);
    }
    for &(number, size) in &own.arrays {
        words.extend([0x0400_0069, short(number), size, 4]);
    }
    words
}
