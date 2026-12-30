//! ID3DXConstantTable の値を書く方法。
//!
//! 呼び出しごとに書くレジスタと語を決めてから、装置の Set{Vertex,Pixel}ShaderConstant{F,I,B} を順に呼ぶ。失敗が返ればそこで止め、
//! その値を返す。型を直さずに写せる形は、渡された番地をそのまま装置へ渡し、直した語はヒープのブロックに置いて呼び終えたら返す。
//! レジスタの計算は [`crate::constants::write`] にある (guest/d3dxset.golden)。

use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_num::len32;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Passed};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::query::resolved;
use super::{INVALIDCALL, S_OK, Tables, opened};
use crate::address::Stride;
use crate::calls::{Need, refused};
use crate::cases::D3dx9Case;
use crate::constants::write::{Cell, Kind, Layout, Refused, Source, Write, planned, pointed, whole_words};

/// E_NOTIMPL。
const E_NOTIMPL: u32 = 0x8000_4001;

/// 値のある所。
#[derive(Clone, Copy)]
pub enum Data {
    /// 引数の値一つ。
    Word(u32),
    /// 番地の並び。
    At(Va),
    /// 行列の番地の並び。
    Pointers(Va),
}

/// 呼んだ方法が書きたいもの。
pub enum Writing {
    /// 表の定数の既定値 (SetDefaults)。
    Defaults,
    /// 定数 `handle` への `words` 語の値。
    Value {
        /// 定数。
        handle: Va,
        /// 渡した値の型と並べ方。
        source: Source,
        /// 値のある所。
        data: Data,
        /// 値の語の数。
        words: u32,
    },
}

/// Set* の方法一つの引数の読み方。
pub trait Values {
    /// ゲストの引数。
    type Args: PortableArgs;

    /// 表と装置と、書きたいもの。
    fn wanted(args: Self::Args) -> (ComObject, ComObject, Writing);
}

/// 装置へ渡す語のある所。
#[derive(Clone, Debug, Save)]
pub enum Words {
    /// ゲストの番地。
    Guest(u32),
    /// 直した語。
    Made(Vec<u32>),
}

/// 装置の一回の呼び出し。
#[derive(Clone, Debug, Save)]
pub struct Call {
    /// 呼ぶ装置の方法の番地。
    target: u32,
    /// 初めのレジスタ。
    start: u32,
    /// レジスタの数。
    count: u32,
    /// 語。
    words: Words,
}

/// 呼び出しの並びと、どこまで呼んだか。
#[derive(Clone, Debug, Save)]
pub struct Sequence {
    /// 装置。
    device: u32,
    /// 直した語を置いたブロック。
    block: Option<u32>,
    /// 呼び出し。
    calls: Vec<Call>,
    /// 次の呼び出しの番号。
    next: u32,
}

/// Set* の続き。
#[derive(Clone, Debug, Save)]
pub enum Setting {
    /// 直した語を置くブロックを取る。
    Staging(Sequence),
    /// 装置の方法を呼んだ。
    Calling(Sequence),
    /// ブロックを返す。次に答える値。
    Freeing(u32),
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

/// 装置 `device` の方法 `number` の番地。
fn method(guest: &mut Guest<'_>, device: ComObject, number: u32) -> Result<u32, Halt> {
    let [table] = guest.words(Va::new(device.0))?;
    let [target] = guest.words(Va::new(Stride { base: table, step: 4 }.at(number)))?;
    Ok(target)
}

/// 番地 `base` の `number` 番目の語の番地。
fn element(base: u32, number: u32) -> Result<u32, Halt> {
    Stride { base, step: 4 }.checked(number).ok_or(Halt::Broken(Broken::State("定数の値の番地")))
}

/// 値の `at` 番目の語。
fn taken(guest: &mut Guest<'_>, data: Data, at: u32) -> Result<u32, Halt> {
    let address = match data {
        Data::Word(word) => return Ok(word),
        Data::At(base) => element(base.get(), at)?,
        Data::Pointers(base) => {
            let at = pointed(at);
            let [pointer] = guest.words(Va::new(element(base.get(), at.matrix)?))?;
            element(pointer, at.word)?
        }
    };
    let [word] = guest.words(Va::new(address))?;
    Ok(word)
}

/// 呼び出し `write` の語のある所を決め、要れば値を読んで直す。
fn filled(guest: &mut Guest<'_>, write: &Write, data: Data) -> Result<Words, Halt> {
    Ok(match (write.direct(), data) {
        (Some(first), Data::At(base)) => Words::Guest(element(base.get(), first)?),
        (_, Data::Word(_) | Data::At(_) | Data::Pointers(_)) => {
            let mut words = Vec::with_capacity(write.cells.len());
            for &cell in &write.cells {
                let read = match cell {
                    Cell::Take { at, .. } => taken(guest, data, at)?,
                    Cell::Fill(word) => word,
                };
                words.push(cell.word(read));
            }
            Words::Made(words)
        }
    })
}

/// 呼び出しの並びを作る。書けないなら、返す値。
fn prepared(state: &mut Tables<'_>, this: ComObject, device: ComObject, writing: Writing) -> Result<Result<Vec<Call>, u32>, Halt> {
    let read = opened(state, this)?;
    let vertex = read.table.vertex();
    let writes = match writing {
        Writing::Defaults => {
            let mut calls = Vec::new();
            for preset in read.table.presets() {
                let words = Words::Guest(Stride { base: read.at.buffer, step: 1 }.at(preset.offset));
                calls.push((preset.set, preset.start, preset.count, words));
            }
            calls
        }
        Writing::Value { handle, source, data, words } => {
            let Some(number) = resolved(&mut state.guest, &read, handle)? else { return Ok(Err(INVALIDCALL)) };
            let writes = match planned(&read.table, number, source, words) {
                Ok(writes) => writes,
                Err(Refused::Object) => return Ok(Err(E_NOTIMPL)),
                Err(Refused::Unmeasured) => return Err(refused(D3dx9Case::UnmeasuredConstantValue)),
            };
            let mut calls = Vec::with_capacity(writes.len());
            for write in &writes {
                calls.push((write.set, write.start, write.count, filled(&mut state.guest, write, data)?));
            }
            calls
        }
    };
    let mut calls = Vec::with_capacity(writes.len());
    for (set, start, count, words) in writes {
        calls.push(Call { target: method(&mut state.guest, device, slot(set, vertex))?, start, count, words });
    }
    Ok(Ok(calls))
}

/// 直した語を置くのに要るバイト数。
fn needed(calls: &[Call]) -> Result<u32, Halt> {
    let words = calls.iter().map(|call| match &call.words {
        Words::Made(words) => words.len(),
        Words::Guest(_) => 0,
    });
    let mut bytes = Some(0_usize);
    for length in words {
        bytes = bytes.zip(length.checked_mul(4)).and_then(|(total, more)| total.checked_add(more));
    }
    bytes.and_then(len32).ok_or(Halt::Exhausted(kome::Resource::BackingBytes))
}

/// 直した語をブロック `block` に順に書いて、呼び出しの語をその番地にする。
fn staged(guest: &mut Guest<'_>, block: u32, calls: &mut [Call]) -> Result<(), Halt> {
    let mut at = block;
    for call in calls {
        let Words::Made(words) = &call.words else { continue };
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        guest.write(Va::new(at), &bytes)?;
        call.words = Words::Guest(at);
        let length = len32(bytes.len()).ok_or(Halt::Broken(Broken::State("定数の語の長さ")))?;
        at = at.checked_add(length).ok_or(Halt::Broken(Broken::State("定数の語の番地")))?;
    }
    Ok(())
}

/// 次の呼び出しを頼む。残りが無ければ、ブロックを返してから `result` を答える。
fn advance(mut sequence: Sequence, result: u32) -> Result<Step<Need, Setting>, Halt> {
    let at = sake_num::host_len(sequence.next);
    let Some(call) = sequence.calls.get(at).filter(|_| result.cast_signed() >= 0) else {
        let answer = if result.cast_signed() < 0 { result } else { S_OK };
        return Ok(match sequence.block {
            Some(block) => Step::Ask(Need::Return(block), Setting::Freeing(answer)),
            None => Step::Done(Answer::new(answer)),
        });
    };
    let Words::Guest(address) = call.words else { return Err(Halt::Broken(Broken::State("置いていない定数の語"))) };
    let args = [sequence.device, call.start, address, call.count].map(Argument::Value).to_vec();
    let invoke = Invoke { target: call.target, args };
    sequence.next = sequence.next.checked_add(1).ok_or(Halt::Broken(Broken::State("定数の呼び出しの番号")))?;
    Ok(Step::Ask(Need::Call(invoke), Setting::Calling(sequence)))
}

/// ID3DXConstantTable の SetDefaults と Set*。引数の読み方は `V`。
pub struct Set<V>(PhantomData<V>);

impl<V: Values> Operation for Set<V> {
    type Args = V::Args;
    type State<'a> = Tables<'a>;
    type Ask = Need;
    type Next = Setting;

    /// # 契約
    /// - 拒む: 表でないポインタと測っていない値なら止まる。読めない値と装置は access violation
    /// - 後: 定数でないハンドルは D3DERR_INVALIDCALL、サンプラーは E_NOTIMPL。書くものが無ければ装置に触れずに S_OK。他は直した語のブロックか装置の初めの方法を頼む @test(super::tests::values_reach_the_device_in_order)
    fn start(mut state: Tables<'_>, args: V::Args) -> Result<Step<Need, Setting>, Halt> {
        let (this, device, writing) = V::wanted(args);
        let calls = match prepared(&mut state, this, device, writing)? {
            Ok(calls) => calls,
            Err(answer) => return Ok(Step::Done(Answer::new(answer))),
        };
        let size = needed(&calls)?;
        let sequence = Sequence { device: device.0, block: None, calls, next: 0 };
        if sequence.calls.iter().any(|call| matches!(call.words, Words::Made(_))) {
            return Ok(Step::Ask(Need::Take(size), Setting::Staging(sequence)));
        }
        advance(sequence, S_OK)
    }

    /// # 契約
    /// - 後: 失敗はそのまま返す。残りがあれば次を呼び、無ければブロックを返して S_OK @test(super::tests::values_reach_the_device_in_order)
    fn resume(mut state: Tables<'_>, next: Setting, reply: u32) -> Result<Step<Need, Setting>, Halt> {
        match next {
            Setting::Staging(mut sequence) => {
                staged(&mut state.guest, reply, &mut sequence.calls)?;
                sequence.block = Some(reply);
                advance(sequence, S_OK)
            }
            Setting::Calling(sequence) => advance(sequence, reply),
            Setting::Freeing(answer) => Ok(Step::Done(Answer::new(answer))),
        }
    }
}

/// SetDefaults。
pub struct SetDefaults;

impl Values for SetDefaults {
    type Args = (ComObject, ComObject);

    fn wanted((this, device): Self::Args) -> (ComObject, ComObject, Writing) {
        (this, device, Writing::Defaults)
    }
}

/// SetValue: 定数の型のままのバイトの値。
pub struct SetValue;

impl Values for SetValue {
    type Args = (ComObject, ComObject, Va, Va, DataLength);

    fn wanted((this, device, handle, data, bytes): Self::Args) -> (ComObject, ComObject, Writing) {
        let source = Source { kind: None, layout: Layout::Dense, gathered: false };
        (this, device, Writing::Value { handle, source, data: Data::At(data), words: whole_words(bytes.0) })
    }
}

macro_rules! singles {
    ($($(#[doc = $doc:literal])+ $name:ident => $kind:ident,)+) => {$(
        $(#[doc = $doc])+
        pub struct $name;

        impl Values for $name {
            type Args = (ComObject, ComObject, Va, Passed);

            fn wanted((this, device, handle, value): Self::Args) -> (ComObject, ComObject, Writing) {
                let source = Source { kind: Some(Kind::$kind), layout: Layout::Dense, gathered: false };
                (this, device, Writing::Value { handle, source, data: Data::Word(value.0), words: 1 })
            }
        }
    )+};
}

singles! {
    /// SetBool。
    SetBool => Bool,
    /// SetInt。
    SetInt => Int,
    /// SetFloat。
    SetFloat => Float,
}

macro_rules! arrays {
    ($($(#[doc = $doc:literal])+ $name:ident => $kind:ident $layout:ident $gathered:literal,)+) => {$(
        $(#[doc = $doc])+
        pub struct $name;

        impl Values for $name {
            type Args = (ComObject, ComObject, Va, Va, DataLength);

            fn wanted((this, device, handle, data, count): Self::Args) -> (ComObject, ComObject, Writing) {
                let source = Source { kind: Some(Kind::$kind), layout: Layout::$layout, gathered: $gathered };
                let data = if source.gathered { Data::Pointers(data) } else { Data::At(data) };
                (this, device, Writing::Value { handle, source, data, words: source.words(count.0) })
            }
        }
    )+};
}

arrays! {
    /// SetBoolArray。
    SetBoolArray => Bool Dense false,
    /// SetIntArray。
    SetIntArray => Int Dense false,
    /// SetFloatArray。
    SetFloatArray => Float Dense false,
    /// SetVectorArray。
    SetVectorArray => Float Lanes false,
    /// SetMatrixArray。
    SetMatrixArray => Float Blocks false,
    /// SetMatrixPointerArray。
    SetMatrixPointerArray => Float Blocks true,
    /// SetMatrixTransposeArray。
    SetMatrixTransposeArray => Float Transposed false,
    /// SetMatrixTransposePointerArray。
    SetMatrixTransposePointerArray => Float Transposed true,
}

macro_rules! ones {
    ($($(#[doc = $doc:literal])+ $name:ident => $layout:ident,)+) => {$(
        $(#[doc = $doc])+
        pub struct $name;

        impl Values for $name {
            type Args = (ComObject, ComObject, Va, Va);

            fn wanted((this, device, handle, data): Self::Args) -> (ComObject, ComObject, Writing) {
                let source = Source { kind: Some(Kind::Float), layout: Layout::$layout, gathered: false };
                (this, device, Writing::Value { handle, source, data: Data::At(data), words: source.words(1) })
            }
        }
    )+};
}

ones! {
    /// SetVector。
    SetVector => Lanes,
    /// SetMatrix。
    SetMatrix => Blocks,
    /// SetMatrixTranspose。
    SetMatrixTranspose => Transposed,
}
