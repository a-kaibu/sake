//! ID3DXConstantTable の値を書く方法。
//!
//! 呼び出しごとに書くレジスタと語を決めてから、装置の Set{Vertex,Pixel}ShaderConstant{F,I,B} を順に呼ぶ。失敗が返ればそこで止め、
//! その値を返す。型を直さずに写せる形は、渡された番地をそのまま装置へ渡す。レジスタの計算は
//! [`sake_d3dx9_core::constants::write`] にある (guest/d3dxset.golden)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, Passed};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake::win::state;
use sake_d3dx9_core::address::Stride;
use sake_d3dx9_core::constants::write::{Cell, ENTRY, Kind, Layout, Refused, Source, Write, planned, pointed, staged, whole_words};
use sake_save::Save;

use super::super::{D3dx9, cases::D3dx9Case, profile::Asked};
use super::{INVALIDCALL, S_OK, opened, resolved};

const NAME: &str = "ID3DXConstantTable の値を書く方法";
const E_NOTIMPL: u32 = 0x8000_4001;

/// 呼び出しの続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 装置。
    #[save(1)]
    device: u32,
    /// 呼び出しと直した語を置いたブロック。
    #[save(2)]
    block: u32,
    /// 次の呼び出しの番号。
    #[save(3)]
    next: u32,
    /// 呼び出しの数。
    #[save(4)]
    calls: u32,
}

impl Job {
    /// 呼び出しの終わりに解くブロック。
    pub(in crate::d3dx9) const fn held(&self) -> Option<Va> {
        Some(Va::new(self.block))
    }
}

/// 値のある所。
#[derive(Clone, Copy)]
enum Data {
    /// 引数の値一つ。
    Word(u32),
    /// 番地の並び。
    At(Va),
    /// 行列の番地の並び。
    Pointers(Va),
}

/// 装置へ渡す語のある所。
enum Words {
    /// ゲストの番地。
    Guest(u32),
    /// 直した語。
    Made(Vec<u32>),
}

/// 装置の一回の呼び出し。
struct Call {
    set: Kind,
    start: u32,
    count: u32,
    words: Words,
}

/// 呼んだ表と装置と定数。
#[derive(Clone, Copy)]
struct Target {
    this: ComObject,
    device: ComObject,
    handle: Va,
}

/// 装置の方法の番号。
const fn slot(set: Kind, vertex: bool) -> u32 {
    match (set, vertex) {
        (Kind::Float, true) => 94,
        (Kind::Int, true) => 96,
        (Kind::Bool, true) => 98,
        (Kind::Float, false) => 109,
        (Kind::Int, false) => 111,
        (Kind::Bool, false) => 113,
    }
}

/// 番地 `base` の `number` 番目の語の番地。
fn element(base: u32, number: u32) -> Result<u32, End> {
    Stride { base, step: 4 }.checked(number).ok_or(state("定数の値の番地"))
}

/// 値の `at` 番目の語。
fn taken(ctx: &mut Ctx<'_, '_, D3dx9>, data: Data, at: u32) -> Result<Result<u32, Reply>, End> {
    let address = match data {
        Data::Word(word) => return Ok(Ok(word)),
        Data::At(base) => element(base.get(), at)?,
        Data::Pointers(base) => {
            let at = pointed(at);
            match word_at(ctx, element(base.get(), at.matrix)?)? {
                Ok(pointer) => element(pointer, at.word)?,
                Err(reply) => return Ok(Err(reply)),
            }
        }
    };
    word_at(ctx, address)
}

fn word_at(ctx: &mut Ctx<'_, '_, D3dx9>, address: u32) -> Result<Result<u32, Reply>, End> {
    Ok(ctx.read_or_raise::<[u8; 4]>(Va::new(address))?.map(u32::from_le_bytes))
}

/// 呼び出し `write` の語のある所を決め、要れば値を読んで直す。
fn filled(ctx: &mut Ctx<'_, '_, D3dx9>, write: &Write, data: Data) -> Result<Result<Call, Reply>, End> {
    let words = match (write.direct(), data) {
        (Some(first), Data::At(base)) => Words::Guest(element(base.get(), first)?),
        (_, Data::Word(_) | Data::At(_) | Data::Pointers(_)) => {
            let mut words = Vec::with_capacity(write.cells.len());
            for &cell in &write.cells {
                let read = match cell {
                    Cell::Take { at, .. } => taken(ctx, data, at)?,
                    Cell::Fill(word) => Ok(word),
                };
                match read {
                    Ok(read) => words.push(cell.word(read)),
                    Err(reply) => return Ok(Err(reply)),
                }
            }
            Words::Made(words)
        }
    };
    Ok(Ok(Call { set: write.set, start: write.start, count: write.count, words }))
}

/// 呼び出しを置き場に並べて、初めの一つを呼ぶ。呼び出しが無ければ装置に触れずに S_OK。
fn started(ctx: &mut Ctx<'_, '_, D3dx9>, device: ComObject, vertex: bool, calls: &[Call]) -> Result<Reply, End> {
    if calls.is_empty() {
        return Ok(Reply::Return(S_OK));
    }
    let count = sake::guest::len32(calls.len()).ok_or(state("定数の呼び出しの数"))?;
    let lengths: Vec<usize> = calls.iter().map(|call| match &call.words {
        Words::Made(words) => words.len(),
        Words::Guest(_) => 0,
    }).collect();
    let staged = staged(&lengths).ok_or(state("定数の呼び出しの置き場"))?;
    let block = ctx.heap_alloc(staged.size)?.ok_or(End::Limit(kome::Resource::BackingBytes))?;
    let mut list = Vec::new();
    let mut values = Vec::new();
    for (call, &offset) in calls.iter().zip(&staged.offsets) {
        let address = match &call.words {
            Words::Guest(address) => *address,
            Words::Made(words) => {
                values.extend(words.iter().flat_map(|word| word.to_le_bytes()));
                Stride { base: block, step: 1 }.checked(offset).ok_or(state("定数の語の番地"))?
            }
        };
        for word in [slot(call.set, vertex), call.start, call.count, address] {
            list.extend_from_slice(&word.to_le_bytes());
        }
    }
    list.extend_from_slice(&values);
    if let Err(reply) = ctx.write_or_raise(Va::new(block), &list)? {
        ctx.heap_return(block, "ID3DXConstantTable の呼び出しの置き場")?;
        return Ok(reply);
    }
    invoke(ctx, Job { device: device.0, block, next: 0, calls: count })
}

/// 置き場の次の呼び出しを呼ぶ。
fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    let at = Stride { base: job.block, step: ENTRY }.checked(job.next).ok_or(state("定数の呼び出しの置き場"))?;
    let mut entry = [0; 4];
    for (number, to) in (0..).zip(entry.iter_mut()) {
        *to = match word_at(ctx, element(at, number)?)? {
            Ok(word) => word,
            Err(reply) => return Ok(reply),
        };
    }
    let [slot, start, count, address] = entry;
    let args = vec![Arg::Value(start), Arg::Value(address), Arg::Value(count)];
    let next = job.next.checked_add(1).ok_or(state("定数の呼び出しの番号"))?;
    leaf::call_method(ctx, ComObject(job.device), slot, args, &Asked::Constants(Job { next, ..job }))
}

/// 装置の方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 置き場が読めなければ access violation
/// - 後: 失敗はそのまま返す。残りがあれば次を呼び、無ければ S_OK @test(sake::guests d3dxset::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Job, u32) -> Result<Reply, End>)]
pub(in crate::d3dx9) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, result: u32) -> Result<Reply, End> {
    if result.cast_signed() < 0 {
        return Ok(Reply::Return(result));
    }
    if job.next == job.calls {
        return Ok(Reply::Return(S_OK));
    }
    invoke(ctx, job)
}

/// 定数 `target` に `data` の `words` 語の値を書く。
fn apply(ctx: &mut Ctx<'_, '_, D3dx9>, target: Target, source: Source, data: Data, words: u32) -> Result<Reply, End> {
    let read = match opened(ctx, NAME, target.this)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let number = match resolved(ctx, &read, target.handle)? {
        Ok(number) => number,
        Err(reply) => return Ok(reply),
    };
    let Some(number) = number else { return Ok(Reply::Return(INVALIDCALL)) };
    let writes = match planned(&read.table, number, source, words) {
        Ok(writes) => writes,
        Err(Refused::Object) => return Ok(Reply::Return(E_NOTIMPL)),
        Err(Refused::Unmeasured) => return Err(unsupported(NAME, D3dx9Case::UnmeasuredConstantValue)),
    };
    let mut calls = Vec::with_capacity(writes.len());
    for write in &writes {
        match filled(ctx, write, data)? {
            Ok(call) => calls.push(call),
            Err(reply) => return Ok(reply),
        }
    }
    started(ctx, target.device, read.table.vertex(), &calls)
}

/// ID3DXConstantTable::SetDefaults。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`
/// - 後: 既定値のある表の定数を順に、写しの中の既定値をそのまま装置へ渡して書く。無ければ装置に触れずに S_OK @test(sake::guests d3dxset::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(super) fn set_defaults(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device): (ComObject, ComObject)) -> Result<Reply, End> {
    let read = match opened(ctx, NAME, this)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let mut calls = Vec::new();
    for preset in read.table.presets() {
        let address = Stride { base: read.at.buffer, step: 1 }.at(preset.offset);
        calls.push(Call { set: preset.set, start: preset.start, count: preset.count, words: Words::Guest(address) });
    }
    started(ctx, device, read.table.vertex(), &calls)
}

/// SetValue。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 定数の型のままの `bytes` バイトの値を書く @test(sake::guests d3dxset::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(super) fn set_value(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device, handle, data, bytes): (ComObject, ComObject, Va, Va, DataLength)) -> Result<Reply, End> {
    let source = Source { kind: None, layout: Layout::Dense, gathered: false };
    apply(ctx, Target { this, device, handle }, source, Data::At(data), whole_words(bytes.0))
}

/// 型 `kind` の値一つを書く。
fn single(ctx: &mut Ctx<'_, '_, D3dx9>, target: Target, kind: Kind, value: Passed) -> Result<Reply, End> {
    apply(ctx, target, Source { kind: Some(kind), layout: Layout::Dense, gathered: false }, Data::Word(value.0), 1)
}

/// 並び `data` の値 `count` 個を書く。
fn many(ctx: &mut Ctx<'_, '_, D3dx9>, target: Target, source: Source, (data, count): (Va, DataLength)) -> Result<Reply, End> {
    let data = if source.gathered { Data::Pointers(data) } else { Data::At(data) };
    apply(ctx, target, source, data, source.words(count.0))
}

macro_rules! singles {
    ($($(#[doc = $doc:literal])+ $name:ident => $kind:ident,)+) => {$(
        $(#[doc = $doc])+
        ///
        /// # 契約
        /// - 拒む: [`apply`] と同じ
        /// - 後: 値一つの並びを書く @test(sake::guests d3dxset::the_default_host_matches_windows)
        #[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject, Va, Passed)) -> Result<Reply, End>)]
        pub(super) fn $name(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device, handle, value): (ComObject, ComObject, Va, Passed)) -> Result<Reply, End> {
            single(ctx, Target { this, device, handle }, Kind::$kind, value)
        }
    )+};
}

singles! {
    /// SetBool。
    set_bool => Bool,
    /// SetInt。
    set_int => Int,
    /// SetFloat。
    set_float => Float,
}

macro_rules! arrays {
    ($($(#[doc = $doc:literal])+ $name:ident => $kind:ident $layout:ident $gathered:literal,)+) => {$(
        $(#[doc = $doc])+
        ///
        /// # 契約
        /// - 拒む: [`apply`] と同じ
        /// - 後: `count` 個の値を書く @test(sake::guests d3dxset::the_default_host_matches_windows)
        #[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject, Va, Va, DataLength)) -> Result<Reply, End>)]
        pub(super) fn $name(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device, handle, data, count): (ComObject, ComObject, Va, Va, DataLength)) -> Result<Reply, End> {
            let source = Source { kind: Some(Kind::$kind), layout: Layout::$layout, gathered: $gathered };
            many(ctx, Target { this, device, handle }, source, (data, count))
        }
    )+};
}

arrays! {
    /// SetBoolArray。
    set_bool_array => Bool Dense false,
    /// SetIntArray。
    set_int_array => Int Dense false,
    /// SetFloatArray。
    set_float_array => Float Dense false,
    /// SetVectorArray。
    set_vector_array => Float Lanes false,
    /// SetMatrixArray。
    set_matrix_array => Float Blocks false,
    /// SetMatrixPointerArray。
    set_matrix_pointer_array => Float Blocks true,
    /// SetMatrixTransposeArray。
    set_matrix_transpose_array => Float Transposed false,
    /// SetMatrixTransposePointerArray。
    set_matrix_transpose_pointer_array => Float Transposed true,
}

macro_rules! ones {
    ($($(#[doc = $doc:literal])+ $name:ident => $layout:ident,)+) => {$(
        $(#[doc = $doc])+
        ///
        /// # 契約
        /// - 拒む: [`apply`] と同じ
        /// - 後: ベクトルか行列一つを書く @test(sake::guests d3dxset::the_default_host_matches_windows)
        #[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
        pub(super) fn $name(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device, handle, data): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
            let source = Source { kind: Some(Kind::Float), layout: Layout::$layout, gathered: false };
            apply(ctx, Target { this, device, handle }, source, Data::At(data), source.words(1))
        }
    )+};
}

ones! {
    /// SetVector。
    set_vector => Lanes,
    /// SetMatrix。
    set_matrix => Blocks,
    /// SetMatrixTranspose。
    set_matrix_transpose => Transposed,
}
