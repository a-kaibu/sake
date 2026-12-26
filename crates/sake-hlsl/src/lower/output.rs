//! 命令と署名と資源の表を、容器に組み立てる。

use sake_num::{Absent, OrAbsent as _};

use crate::numbers::short;
use crate::Refusal;

use crate::kinds::{Class, Norm, Object, Type};
use crate::tree::{Program, Variable};
use crate::usage::Word;
use crate::lower::allocate::{allocate, seated};
use crate::lower::clean::{self, walk};
use crate::lower::code::{Base, Cell, Op, Step, Target};
use crate::lower::convert::{Sort, sort};
use crate::lower::definition::{self, Binding, Buffer, Entry};
use crate::lower::emit::{Bound, Writer};
use crate::lower::entry::{Constants, Failed, Lowered, initial, touched};
use crate::lower::semantic::{INNER, Role, STENCIL};
use crate::lower::signature::{self, Element, Stage};
use crate::lower::statistics::{self, Counts};
use crate::lower::storage::{GLOBALS, PARAMETERS, WRITTEN};
use crate::lower::{bind, layout};

/// 物の種類の、命令での次元の番号と、反映での次元の番号。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 物の種類の、命令での次元の番号と、反映での次元の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Class) -> Option<(u32, u32)>)]
const fn dimensions(class: Class) -> Option<(u32, u32)> {
    Some(match class {
        Class::Buffer => (1, 1),
        Class::Texture1 => (2, 2),
        Class::Texture2 => (3, 4),
        Class::Texture2Ms => (4, 6),
        Class::Texture3 => (5, 8),
        Class::Cube => (6, 9),
        Class::Texture1Array => (7, 3),
        Class::Texture2Array => (8, 5),
        Class::Texture2MsArray => (9, 7),
        Class::CubeArray => (10, 10),
        Class::Bytes | Class::Structured | Class::Append | Class::Consume | Class::RwBuffer | Class::RwBytes | Class::RwStructured | Class::RwTexture1 | Class::RwTexture1Array | Class::RwTexture2 | Class::RwTexture2Array | Class::RwTexture3 | Class::RovBuffer | Class::RovBytes | Class::RovStructured | Class::RovTexture1 | Class::RovTexture1Array | Class::RovTexture2 | Class::RovTexture2Array | Class::RovTexture3 | Class::Texture | Class::Sampler | Class::Comparison | Class::Sampler1 | Class::Sampler2 | Class::Sampler3 | Class::SamplerCube | Class::InputPatch | Class::OutputPatch | Class::Points | Class::Lines | Class::Triangles | Class::Blend | Class::Depth | Class::Raster | Class::Vertex | Class::Pixel | Class::Geometry | Class::Hull | Class::Domain | Class::Compute | Class::Target | Class::DepthView | Class::StateBlock => return None,
    })
}

/// 物の答えの元の型の番号と、成分の数。
///
/// # 契約
/// - 後: 物の答えの元の型の番号と、成分の数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Object) -> (u32, u32))]
fn returned(object: &Object) -> (u32, u32) {
    let number = object.element.as_ref().and_then(Type::as_number);
    let code = number.map(|number| match (number.norm, sort(number.scalar)) {
        (Norm::Unsigned, _) => 1,
        (Norm::Signed, _) => 2,
        (Norm::Plain, Sort::Int) => 3,
        (Norm::Plain, Sort::Uint | Sort::Bool) => 4,
        (Norm::Plain, Sort::Real) => 5,
    }).absent(Absent::Omitted, 5);
    (code, number.map(|number| u32::from(number.shape.size())).absent(Absent::Omitted, 4))
}

/// 使った物1つ。
#[derive(Debug)]
struct Thing {
    /// 変数の番号と、並びの中の番号。
    key: (usize, u32),
    /// 型。
    object: Object,
    /// 割り当てた番号。
    slot: u32,
    /// 番号が書かれていたか。
    fixed: bool,
}

/// 書かれた番号を避けて、番号を割り当てる。`asks` は (書かれた番号, 数)。
///
/// # 契約
/// - 後: 書かれた番号を避けた番号。空きが無ければ、どの対象の上限も越える `u32::MAX` @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[(Option<u32>, u32)], &[(u32, u32)]) -> Vec<u32>)]
pub(super) fn slotted(asks: &[(Option<u32>, u32)], held: &[(u32, u32)]) -> Vec<u32> {
    let mut taken: Vec<(u32, u32)> = held.iter().copied().chain(asks.iter().filter_map(|&(written, count)| Some((written?, count)))).collect();
    asks.iter()
        .map(|&(written, count)| {
            written.absent_with(Absent::Omitted, || {
                let end = |own: u32| own.saturating_add(count);
                let free = (0..=u32::from(u16::MAX)).find(|&at| taken.iter().all(|&(from, length)| end(at) <= from || at >= from.saturating_add(length)));
                let at = free.absent(Absent::Omitted, u32::MAX);
                taken.push((at, count));
                at
            })
        })
        .collect()
}

/// 種類 `letter` のレジスタの番号が書かれているか。
///
/// # 契約
/// - 後: 種類 `letter` のレジスタの番号が書かれているなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Variable) -> bool)]
pub(super) fn stated(own: &Variable) -> bool {
    own.register.as_ref().is_some_and(|register| matches!(register.letter, b'c' | b's' | b't' | b'u'))
}

/// 使った物に番号を割り当てる。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: 使った物に番号を割り当てる @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Program, &sake_ordered::BTreeSet<(usize, u32)>) -> Result<Vec<Thing>, Failed>)]
fn things(program: &Program, keys: &sake_ordered::BTreeSet<(usize, u32)>) -> Result<Vec<Thing>, Failed> {
    let mut variables: Vec<usize> = keys.iter().map(|own| own.0).collect();
    variables.dedup();
    let mut made = Vec::new();
    for sampler in [true, false] {
        let mut own = Vec::new();
        for &number in &variables {
            let Some(variable) = program.variables.get(number) else { continue };
            let Some(object) = variable.kind.innermost().as_object() else { return Err(Failed::Refused(Refusal::ResourceValue)) };
            if object.class.samples() == sampler {
                let written = variable.register.as_ref().filter(|register| register.letter == if sampler { b's' } else { b't' }).map(|register| register.number);
                own.push((number, object.clone(), written, short(layout::count(&variable.kind))));
            }
        }
        let asks: Vec<(Option<u32>, u32)> = own.iter().map(|one| (one.2, one.3)).collect();
        for ((number, object, written, _), slot) in own.into_iter().zip(slotted(&asks, &[])) {
            for &(_, at) in keys.iter().filter(|key| key.0 == number) {
                made.push(Thing { key: (number, at), object: (*object).clone(), slot: slot.saturating_add(at), fixed: written.is_some() });
            }
        }
    }
    made.sort_by_key(|own| (!own.object.class.samples(), own.slot));
    Ok(made)
}

/// 使った `cbuffer`: 番号ごとの、割り当てた番号と、宣言での大きさと、番号で選んで読むか。
type Blocks = Vec<(usize, u32, u32, bool)>;

/// `cbuffer` に書かれた番号。使わなくても、他の `cbuffer` は置けない。
///
/// # 契約
/// - 後: `cbuffer` に書かれた番号。使わなくても、他の `cbuffer` は置けない @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Program) -> Vec<(u32, u32)>)]
pub(super) fn held(program: &Program) -> Vec<(u32, u32)> {
    let mut numbers = Vec::new();
    for block in &program.blocks {
        if let Some(register) = &block.register
            && !block.texture
            && register.letter == b'b'
        {
            numbers.push((register.number, 1));
        }
    }
    numbers
}

/// 使った `cbuffer` に番号を割り当てる。
///
/// # 契約
/// - 後: 使った `cbuffer` に番号を割り当てる @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, &Constants) -> Blocks)]
fn blocks(own: &Lowered<'_>, constants: &Constants) -> Blocks {
    let asks: Vec<(Option<u32>, u32)> = constants
        .keys()
        .map(|&block| {
            let written = block.checked_sub(WRITTEN).and_then(|at| own.program.blocks.get(at)).and_then(|own| own.register.as_ref());
            (written.filter(|register| register.letter == b'b').map(|register| register.number), 1)
        })
        .collect();
    let slots = slotted(&asks, &held(own.program));
    constants
        .iter()
        .zip(slots)
        .map(|((&block, reads), slot)| {
            let end = reads.iter().map(|&(at, _, moved)| if moved { reach(own, block, at) } else { at.saturating_add(1) }).max().absent(Absent::Empty, 1);
            (block, slot, end, reads.iter().any(|own| own.2))
        })
        .collect()
}

/// `cbuffer` `block` のレジスタ `at` を含む変数の終わりのレジスタ。
///
/// # 契約
/// - 後: `cbuffer` `block` のレジスタ `at` を含む変数の終わりのレジスタ @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, usize, u32) -> u32)]
fn reach(own: &Lowered<'_>, block: usize, at: u32) -> u32 {
    let ends = own.seats.iter().filter_map(|(number, seat)| {
        let kind = &own.program.variables.get(*number).filter(|_| seat.0 == block)?.kind;
        let end = seat.1.saturating_add(layout::extent(kind, own.ask.row).0);
        (seat.1 >> 4 <= at && at.saturating_mul(16) < end).then(|| end.div_ceil(16))
    });
    ends.max().absent_with(Absent::Empty, || at.saturating_add(1))
}

/// 資源の区画。
///
/// # 契約
/// - 後: 資源の区画 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, &[Thing], &Blocks, &Constants) -> Vec<u8>)]
fn definitions(own: &Lowered<'_>, things: &[Thing], blocks: &Blocks, constants: &Constants) -> Vec<u8> {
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
/// - 変える: inputs
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], &mut [Element]) -> ())]
fn marked(steps: &[Step], inputs: &mut [Element]) {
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
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], &Element) -> u8)]
fn written(steps: &[Step], row: &Element) -> u8 {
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

/// 宣言の語。
///
/// # 契約
/// - 後: 宣言の語 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, &[Thing], &Blocks, u32) -> Vec<u32>)]
fn declared(own: &Lowered<'_>, things: &[Thing], blocks: &Blocks, temps: u32) -> Vec<u32> {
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

/// 要る機能の印。
///
/// # 契約
/// - 後: 要る機能の印 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Lowered, &[Step]) -> u32)]
fn needed(own: &Lowered<'_>, steps: &[Step]) -> u32 {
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
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[Step], &[Element]) -> Vec<bool>)]
fn evaluations(steps: &[Step], inputs: &[Element]) -> Vec<bool> {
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
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(Lowered) -> Result<Vec<u8>, Failed>)]
pub(super) fn container(mut own: Lowered<'_>) -> Result<Vec<u8>, Failed> {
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
