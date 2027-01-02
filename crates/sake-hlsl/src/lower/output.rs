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
use crate::lower::signature::{self, Element};
use sake_shader::validate::Stage;
use crate::lower::statistics::{self, Counts};
use crate::lower::storage::{GLOBALS, PARAMETERS, WRITTEN};
use crate::lower::{bind, layout};
mod container;
pub(super) use container::{container};

/// 物の種類の、命令での次元の番号と、反映での次元の番号。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 物の種類の、命令での次元の番号と、反映での次元の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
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
#[flux_rs::spec(fn(&Variable) -> bool)]
pub(super) fn stated(own: &Variable) -> bool {
    own.register.as_ref().is_some_and(|register| matches!(register.letter, b'c' | b's' | b't' | b'u'))
}

/// 使った物に番号を割り当てる。
///
/// # 契約
/// - 拒む: 読めない形なら `Err`
/// - 後: 使った物に番号を割り当てる @test(sake::guests d3dcompile::the_default_host_matches_windows)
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
#[flux_rs::spec(fn(&Lowered, usize, u32) -> u32)]
fn reach(own: &Lowered<'_>, block: usize, at: u32) -> u32 {
    let ends = own.seats.iter().filter_map(|(number, seat)| {
        let kind = &own.program.variables.get(*number).filter(|_| seat.0 == block)?.kind;
        let end = seat.1.saturating_add(layout::extent(kind, own.ask.row).0);
        (seat.1 >> 4 <= at && at.saturating_mul(16) < end).then(|| end.div_ceil(16))
    });
    ends.max().absent_with(Absent::Empty, || at.saturating_add(1))
}
