//! 定義と区画を書き出す。
use super::*;
mod declarations;
pub(super) use declarations::{declared};

/// 資源の区画。
///
/// # 契約
/// - 後: 資源の区画 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Lowered, &[Thing], &Blocks, &Constants) -> Vec<u8>)]
pub(super) fn definitions(own: &Lowered<'_>, things: &[Thing], blocks: &Blocks, constants: &Constants) -> Vec<u8> {
    let program = own.program;
    let mut bindings: Vec<Binding> = Vec::new();
    let mut last = None;
    for thing in things {
        let Some(variable) = program.variables.get(thing.key.0) else { continue };
        let mut name = variable.name.clone();
        let whole = own.ask.target.major < 5;
        let count = thing.key.1.saturating_add(1);
        if whole && last == Some(thing.key.0) {
            if let Some(binding) = bindings.last_mut() {
                binding.count = count;
            }
            continue;
        }
        last = Some(thing.key.0);
        let (slot, count) = if whole { (thing.slot.saturating_sub(thing.key.1), count) } else { (thing.slot, 1) };
        if !whole && variable.kind.as_array().is_some() {
            name.extend(format!("[{}]", thing.key.1).into_bytes());
        }
        let fixed = u32::from(thing.fixed);
        let binding = match dimensions(thing.object.class) {
            None => {
                let flags = fixed | if thing.object.class == Class::Comparison { 2 } else { 0 };
                Binding { name, kind: 3, returns: 0, dimension: 0, samples: 0, slot, count, flags }
            }
            Some((_, dimension)) => {
                let (returns, width) = returned(&thing.object);
                let samples = match thing.object.class {
                    Class::Texture2Ms | Class::Texture2MsArray => thing.object.count.absent(Absent::Omitted, 0),
                    Class::Buffer | Class::Bytes | Class::Structured | Class::Append | Class::Consume | Class::RwBuffer | Class::RwBytes | Class::RwStructured | Class::Texture1 | Class::Texture1Array | Class::Texture2 | Class::Texture2Array | Class::Texture3 | Class::Cube | Class::CubeArray | Class::RwTexture1 | Class::RwTexture1Array | Class::RwTexture2 | Class::RwTexture2Array | Class::RwTexture3 | Class::RovBuffer | Class::RovBytes | Class::RovStructured | Class::RovTexture1 | Class::RovTexture1Array | Class::RovTexture2 | Class::RovTexture2Array | Class::RovTexture3 | Class::Texture | Class::Sampler | Class::Comparison | Class::Sampler1 | Class::Sampler2 | Class::Sampler3 | Class::SamplerCube | Class::InputPatch | Class::OutputPatch | Class::Points | Class::Lines | Class::Triangles | Class::Blend | Class::Depth | Class::Raster | Class::Vertex | Class::Pixel | Class::Geometry | Class::Hull | Class::Domain | Class::Compute | Class::Target | Class::DepthView | Class::StateBlock => u32::MAX,
                };
                Binding { name, kind: 2, returns, dimension, samples, slot, count, flags: fixed | (width.saturating_sub(1) << 2) }
            }
        };
        bindings.push(binding);
    }
    let named = |block: usize| match block {
        GLOBALS => (b"$Globals".to_vec(), false, false),
        PARAMETERS => (b"$Params".to_vec(), false, false),
        _ => block.checked_sub(WRITTEN).and_then(|at| program.blocks.get(at)).map(|own| {
            (own.name.clone(), own.register.is_some(), own.texture)
        }).absent(Absent::PastEnd, (Vec::new(), false, false)),
    };
    let mut sorted = blocks.clone();
    sorted.sort_by_key(|own| own.1);
    for (block, slot, _, _) in sorted {
        let (name, fixed, _) = named(block);
        bindings.push(Binding { name, kind: 0, returns: 0, dimension: 0, samples: 0, slot, count: 1, flags: u32::from(fixed) });
    }
    let mut buffers = Vec::new();
    for &(block, _, _, _) in blocks {
        let reads = constants.get(&block).map(Vec::as_slice).absent(Absent::NotFound, &[][..]);
        let mut entries = Vec::new();
        let mut size = 0;
        let mut listed: Vec<(&usize, &(usize, u32))> = own.seats.iter().filter(|(_, seat)| seat.0 == block).collect();
        listed.sort_by_key(|(number, _)| block != GLOBALS || program.variables.get(**number).is_none_or(|own| !stated(own)));
        for (&number, seat) in listed {
            let Some(variable) = program.variables.get(number) else { continue };
            let kind = variable.kind.clone();
            let end = seat.1.saturating_add(layout::extent(&kind, own.ask.row).0);
            size = size.max(end);
            let used = reads.iter().any(|&(slot, lane, _)| {
                let at = slot.saturating_mul(16).saturating_add(u32::from(lane).saturating_mul(4));
                seat.1 <= at && at < end
            });
            let initial = initial(program, number, &own.seats, own.ask);
            entries.push(Entry { name: variable.name.clone(), kind, start: seat.1, used, initial });
        }
        let (name, _, texture) = named(block);
        buffers.push(Buffer { name, entries, size, texture });
    }
    let kind: u32 = match own.ask.target.stage {
        Stage::Pixel => 0xffff,
        Stage::Vertex => 0xfffe,
    };
    let target = own.ask.target;
    let version = (kind << 16) | (u32::from(target.major) << 8) | u32::from(target.minor);
    definition::section(version, target.major >= 5, own.ask.flags, own.ask.row, &bindings, &buffers)
}

/// 入力の使った成分を印す。
///
/// # 契約
/// - 後: 入力の使った成分を印す @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], &mut [Element]) -> ())]
pub(super) fn marked(steps: &[Step], inputs: &mut [Element]) {
    let mut read = |cell: Cell| {
        if let Base::Special(kind) = cell.base {
            for own in inputs.iter_mut() {
                if own.role == Role::Special(kind) {
                    own.used = 1;
                }
            }
        }
        if let Base::Input(register, lane) = cell.base {
            for own in inputs.iter_mut() {
                let bit = 1_u8.wrapping_shl(u32::from(lane));
                if own.register == Some(register) && own.mask() & bit != 0 {
                    own.used |= bit;
                }
            }
        }
    };
    walk(steps, &mut |step| {
        for cell in clean::sources(step) {
            read(cell);
        }
    });
}

/// 出力の行 `row` のうち、書く命令のある成分。書き先のレジスタが無ければ無し。
///
/// # 契約
/// - 後: 出力の行 `row` のうち、書く命令のある成分。書き先のレジスタが無ければ無し @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], &Element) -> u8)]
pub(super) fn written(steps: &[Step], row: &Element) -> u8 {
    let Some(register) = row.register else { return 0 };
    let mut made = 0;
    walk(steps, &mut |step| {
        if let Step::Do(own) = step {
            for out in own.outs.iter().flatten().filter(|out| out.target == Target::Output(register)) {
                made |= out.lanes.iter().fold(0_u8, |sum, own| sum | 1_u8.wrapping_shl(u32::from(own.0)));
            }
        }
    });
    made
}

/// 要る機能の印。
///
/// # 契約
/// - 後: 要る機能の印 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Lowered, &[Step]) -> u32)]
pub(super) fn needed(own: &Lowered<'_>, steps: &[Step]) -> u32 {
    let mut bytes = false;
    walk(steps, &mut |step| bytes |= matches!(step, Step::Do(own) if own.op == Op::MSAD));
    let input = own.inputs.iter().any(|row| row.role == Role::Special(INNER));
    let output = own.outputs.iter().any(|row| row.role == Role::Special(STENCIL));
    let early = own.ask.target.stage == Stage::Vertex && own.outputs.iter().any(|row| matches!(row.role, Role::Named(4 | 5)));
    let mut made = 0;
    for (needs, bit) in [(bytes, 0x40), (output, 0x200), (input, 0x400), (early, 0x2000)] {
        if needs {
            made |= bit;
        }
    }
    made
}

/// 入力を補間し直す命令ごとに、補間しない入力を読むか。
///
/// # 契約
/// - 後: 入力を補間し直す命令ごとに、補間しない入力を読むか @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Step], &[Element]) -> Vec<bool>)]
pub(super) fn evaluations(steps: &[Step], inputs: &[Element]) -> Vec<bool> {
    let mut made = Vec::new();
    walk(steps, &mut |step| {
        if let Step::Do(own) = step
            && own.op.evaluates()
        {
            let first = own.sources.first().and_then(|all| all.first());
            made.push(first.is_some_and(|cell| {
                let Base::Input(register, _) = cell.base else { return false };
                inputs.iter().any(|row| row.register == Some(register) && row.mode == 1)
            }));
        }
    });
    made
}

/// 容器。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: 資源・署名・命令・統計の区画を、実機の順に並べた容器のバイト @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(Lowered) -> Result<Vec<u8>, Failed>)]
pub(in crate::lower) fn container(mut own: Lowered<'_>) -> Result<Vec<u8>, Failed> {
    let mut steps = core::mem::take(&mut own.steps);
    marked(&steps, &mut own.inputs);
    for row in &mut own.outputs {
        row.used = row.mask() & (row.used | written(&steps, row));
    }
    let (keys, constants) = touched(&steps);
    if constants.keys().any(|block| block.checked_sub(WRITTEN).and_then(|at| own.program.blocks.get(at)).is_some_and(|own| own.texture)) {
        return Err(Failed::Refused(Refusal::TextureBuffer));
    }
    if own.program.variables.iter().any(|own| own.usage.has(Word::Group)) {
        return Err(Failed::Refused(Refusal::GroupShared));
    }
    let faults = bind::checked(&own, &keys, &constants);
    if !faults.is_empty() {
        return Err(Failed::Wrong(faults));
    }
    let things = things(own.program, &keys)?;
    let blocks = blocks(&own, &constants);
    let before = usize::from((own.ask.target.major, own.ask.target.minor) > (4, 0)).saturating_add(usize::from(!own.table.is_empty()));
    let faults = bind::oversized(blocks.iter().map(|own| own.2), before);
    if !faults.is_empty() {
        return Err(Failed::Wrong(faults));
    }
    let (seats, count) = allocate(&steps).ok_or(Failed::Refused(Refusal::ManyRegisters))?;
    if !seated(&steps, &seats) {
        return Err(Failed::Refused(Refusal::LostValue));
    }
    crate::lower::order::arrange(&mut steps, &seats, &blocks.iter().map(|own| own.0).collect::<Vec<_>>());
    let slots = blocks.iter().map(|own| (own.0, own.1)).collect();
    let bounds = things
        .iter()
        .map(|own| {
            let (dimension, _) = dimensions(own.object.class).absent(Absent::Omitted, (0, 0));
            (own.key, Bound { slot: own.slot, dimension, returns: returned(&own.object).0.saturating_mul(0x1111) })
        })
        .collect();
    let modern = own.ask.target.major >= 5;
    let mut writer =
        Writer { words: Vec::new(), seats: &seats, spare: count, spared: false, blocks: slots, things: bounds, modern, count: 0, lost: false };
    writer.steps(&steps);
    if writer.lost {
        return Err(Failed::Refused(Refusal::LostValue));
    }
    let temps = count.saturating_add(u32::from(writer.spared));
    let mut words = declared(&own, &things, &blocks, temps);
    words.extend(&writer.words);
    let flats: Vec<bool> = evaluations(&steps, &own.inputs);
    if let Some(at) = flats.iter().position(|flat| *flat) {
        return Err(Failed::Wrong(vec![bind::uneven(&words, at)]));
    }
    let kind = u32::from(own.ask.target.stage == Stage::Vertex);
    let length = short(words.len()).saturating_add(2);
    let version = (kind << 16) | (u32::from(own.ask.target.major) << 4) | u32::from(own.ask.target.minor);
    let code: Vec<u8> = [version, length].iter().chain(&words).flat_map(|word| word.to_le_bytes()).collect();
    let counts = Counts {
        all: writer.count,
        temps,
        table: short(own.table.len()),
        signature: short(own.inputs.iter().chain(&own.outputs).filter(|row| row.used != 0).count()),
        samples: u32::from(own.ask.target.stage == Stage::Pixel && own.inputs.iter().any(|row| row.used != 0 && row.role == Role::Named(10))),
        arrays: own.arrays.iter().map(|own| own.1).sum(),
    };
    let statistics = statistics::section(&steps, &seats, counts, modern);
    let resources = definitions(&own, &things, &blocks, &constants);
    let (inputs, outputs) = (signature::section(&own.inputs, false), signature::section(&own.outputs, true));
    let needs: Vec<u8> = [needed(&own, &steps), 0].iter().flat_map(|word| word.to_le_bytes()).collect();
    let mut parts: Vec<([u8; 4], &[u8])> = vec![
        (*b"RDEF", &resources),
        (*b"ISGN", &inputs),
        (*b"OSGN", &outputs),
        (if modern { *b"SHEX" } else { *b"SHDR" }, &code),
        (*b"STAT", &statistics),
    ];
    if needed(&own, &steps) != 0 {
        parts.insert(4, (*b"SFI0", &needs));
    }
    sake_shader::dxbc::assemble(&parts).ok_or(Failed::Refused(Refusal::ManyRegisters))
}
