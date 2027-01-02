//! つなぎの module (sake_wasm::chain) の呼び口 `call` の試験: wasmi の上で、ホストの記憶と状態の記憶を別に作り、
//! 呼び口の `call` がブロックの前後で状態の記憶を写し、欄が無ければ何も写さずに -1 を返すことと、初回呼び出しの
//! `warm` が TF だけを立ててブロックを一度呼び、Interpret で返ったかを答えることを確かめる。

use sake_wasm::abi::STATE_LEN;
use sake_wasm::chain;
use wasm_encoder::{CodeSection, EntityType, ExportKind, ExportSection, Function, FunctionSection, ImportSection, Instruction, MemArg, TypeSection, ValType};
use wasmi::{Engine, Func, Instance, Linker, Memory, MemoryType, Module, Nullable, Ref, RefType, Store, Table, TableType};

/// 試験の失敗 (何が起きたか)。
type Outcome<T> = Result<T, String>;

/// ホストの記憶の中の状態の記憶の位置。
const AT: usize = 0x100;
/// ブロックが返す番号。
const RETURNED: i32 = 7;

/// ブロックの module (`run` だけを export し、状態の記憶を import する)。本体は `body`。
fn module_with(body: &Function) -> Vec<u8> {
    let mut types = TypeSection::new();
    types.ty().function([ValType::I64], [ValType::I32]);
    let mut imports = ImportSection::new();
    imports.import("env", "state", EntityType::Memory(wasm_encoder::MemoryType { minimum: 1, maximum: None, memory64: false, shared: false, page_size_log2: None }));
    let mut functions = FunctionSection::new();
    functions.function(0);
    let mut exports = ExportSection::new();
    exports.export("run", ExportKind::Func, 0);
    let mut code = CodeSection::new();
    code.function(body);
    let mut module = wasm_encoder::Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}

/// 語の読み書きの指定 (状態の記憶、`offset`)。
const fn word_at(offset: u64) -> MemArg {
    MemArg { offset, align: 2, target: wasm_encoder::MemArgTarget::Memory(0), ordering: None }
}

/// 入口で見た状態の記憶の EFLAGS・LAZY_OP・実行量を状態の記憶の外 ([`PROBE`] から) に書き、EFLAGS に TF があれば
/// Interpret、無ければ [`RETURNED`] を返すブロック (生成したブロックの入口と同じ約束)。
fn probe() -> Vec<u8> {
    let at = |offset: u32| word_at(u64::from(offset));
    let mut body = Function::new([]);
    for (slot, offset) in [(PROBE, sake_wasm::abi::FLAGS), (PROBE_LAZY, sake_wasm::abi::LAZY_OP)] {
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::I32Const(0));
        body.instruction(&Instruction::I32Load(at(offset)));
        body.instruction(&Instruction::I32Store(word_at(slot)));
    }
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::LocalGet(0));
    body.instruction(&Instruction::I32WrapI64);
    body.instruction(&Instruction::I32Store(word_at(PROBE_BUDGET)));
    body.instruction(&Instruction::I32Const(sake_wasm::abi::Code::Interpret.number()));
    body.instruction(&Instruction::I32Const(RETURNED));
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Load(at(sake_wasm::abi::FLAGS)));
    body.instruction(&Instruction::I32Const(sake_cpu::Flags::TF.cast_signed()));
    body.instruction(&Instruction::I32And);
    body.instruction(&Instruction::Select);
    body.instruction(&Instruction::End);
    module_with(&body)
}

/// [`probe`] が入口の EFLAGS を書く状態の記憶の位置 (状態の記憶と欄の印の外)。
const PROBE: u64 = 0x8000;
/// [`probe`] が入口の LAZY_OP を書く位置。
const PROBE_LAZY: u64 = 0x8004;
/// [`probe`] が実行量 (の下位 32 ビット) を書く位置。
const PROBE_BUDGET: u64 = 0x8008;

/// 状態の記憶の 0 の語に実行量 (の下位 32 ビット) を足して [`RETURNED`] を返すブロック。
fn block() -> Vec<u8> {
    let word = word_at(0);
    let mut body = Function::new([]);
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Const(0));
    body.instruction(&Instruction::I32Load(word));
    body.instruction(&Instruction::LocalGet(0));
    body.instruction(&Instruction::I32WrapI64);
    body.instruction(&Instruction::I32Add);
    body.instruction(&Instruction::I32Store(word));
    body.instruction(&Instruction::I32Const(RETURNED));
    body.instruction(&Instruction::End);
    module_with(&body)
}

/// 呼び口とブロックの Instance と、二つの記憶と表。
struct World {
    store: Store<()>,
    state: Memory,
    guest: Memory,
    blocks: Table,
    call: wasmi::TypedFunc<(i32, i32, i64), i32>,
    warm: wasmi::TypedFunc<i32, i32>,
    run: Func,
    probe: Func,
    links: Table,
}

/// 状態の記憶の初めのバイト (ブロックが入る前に写されなければ残る)。
const STALE: u8 = 0xEE;

/// 状態の記憶の `at` バイト目に置く値 (ホストの記憶の側)。
fn pattern(at: usize) -> u8 {
    u8::try_from(at % 251).unwrap_or(0)
}

/// 記憶 `memory` の `at` からの `len` バイト。
fn bytes(store: &Store<()>, memory: Memory, at: usize, len: usize) -> Outcome<Vec<u8>> {
    let end = at.checked_add(len).ok_or("範囲があふれる")?;
    memory.data(store).get(at..end).map(<[u8]>::to_vec).ok_or_else(|| format!("{at:#x}..{end:#x} が記憶の外"))
}

/// 記憶 `memory` の `at` の語。
fn word(store: &Store<()>, memory: Memory, at: usize) -> Outcome<u32> {
    let got = bytes(store, memory, at, 4)?;
    let array: [u8; 4] = got.try_into().map_err(|_| "語が 4 バイトでない")?;
    Ok(u32::from_le_bytes(array))
}

/// 呼び口とブロックを作り、ホストの記憶の [`AT`] に状態の記憶 (i 番目のバイトは [`pattern`]) を置く。表は空。
fn world() -> Outcome<World> {
    let engine = Engine::default();
    let mut store = Store::new(&engine, ());
    let state = Memory::new(&mut store, MemoryType::new(sake_wasm::abi::STATE_PAGES, None)).map_err(|error| format!("{error:?}"))?;
    let guest = Memory::new(&mut store, MemoryType::new(1, None)).map_err(|error| format!("{error:?}"))?;
    state.data_mut(&mut store).fill(STALE);
    let end = AT.checked_add(STATE_LEN).ok_or("範囲があふれる")?;
    let laid: Vec<u8> = (0..STATE_LEN).map(pattern).collect();
    guest.data_mut(&mut store).get_mut(AT..end).ok_or("状態の記憶が記憶の外")?.copy_from_slice(&laid);
    let blocks = Table::new(&mut store, TableType::new(RefType::Func, 0, None), Ref::Func(Nullable::Null)).map_err(|error| format!("{error:?}"))?;
    let instantiate = |store: &mut Store<()>, bytes: &[u8], extern_: &[(&str, wasmi::Extern)]| -> Outcome<Instance> {
        let module = Module::new(&engine, bytes).map_err(|error| format!("{error:?}"))?;
        let mut linker = Linker::<()>::new(&engine);
        for (name, item) in extern_ {
            linker.define("env", name, *item).map_err(|error| format!("{error:?}"))?;
        }
        linker.instantiate_and_start(store, &module).map_err(|error| format!("{error:?}"))
    };
    let links = Table::new(&mut store, TableType::new(RefType::Func, sake_wasm::abi::LINK_SLOTS, Some(sake_wasm::abi::LINK_SLOTS)), Ref::Func(Nullable::Null)).map_err(|error| format!("{error:?}"))?;
    let caller = instantiate(&mut store, &chain::module(), &[("state", state.into()), ("guest", guest.into()), ("links", links.into()), ("blocks", blocks.into())])?;
    let block = instantiate(&mut store, &block(), &[("state", state.into())])?;
    let call = caller.get_typed_func::<(i32, i32, i64), i32>(&store, chain::CALL_EXPORT).map_err(|error| format!("{error:?}"))?;
    let warm = caller.get_typed_func::<i32, i32>(&store, chain::WARM_EXPORT).map_err(|error| format!("{error:?}"))?;
    let run = block.get_func(&store, "run").ok_or("ブロックに run が無い")?;
    let probed = instantiate(&mut store, &probe(), &[("state", state.into())])?;
    let probe = probed.get_func(&store, "run").ok_or("探りのブロックに run が無い")?;
    Ok(World { store, state, guest, blocks, call, warm, run, probe, links })
}

/// つなぎの module は始まりに、つなぎの表のどの欄も何もせずに Next を返す関数にする (ブロックは欄が空かを
/// 確かめずに移るので、外した後に印が残った欄へ移っても Next で返る)。
#[test]
fn every_link_slot_answers_next_before_a_block_is_placed() -> Outcome<()> {
    let mut world = world()?;
    for slot in [0, 1, u64::from(sake_wasm::abi::LINK_SLOTS - 1)] {
        let Some(Ref::Func(Nullable::Val(run))) = world.links.get(&world.store, slot) else { return Err(format!("欄 {slot} が空")) };
        let run = run.typed::<i64, i32>(&world.store).map_err(|error| format!("{error:?}"))?;
        let code = run.call(&mut world.store, 1).map_err(|error| format!("{error:?}"))?;
        if code != sake_wasm::abi::Code::Next.number() {
            return Err(format!("欄 {slot} の返る理由の番号 {code}"));
        }
    }
    Ok(())
}

/// 欄のブロックを呼ぶと、状態の記憶をホストの記憶から写してから呼び、返った後に全て写し戻す。
#[test]
fn the_caller_copies_the_state_around_the_block_it_calls() -> Outcome<()> {
    let mut world = world()?;
    let at = i32::try_from(AT).map_err(|_| "位置が i32 に収まらない")?;
    let before = word(&world.store, world.guest, AT)?;
    world.blocks.grow(&mut world.store, 2, Ref::Func(Nullable::Null)).map_err(|error| format!("{error:?}"))?;
    world.blocks.set(&mut world.store, 1, Ref::Func(Nullable::Val(world.run))).map_err(|error| format!("{error:?}"))?;
    let code = world.call.call(&mut world.store, (1, at, 10)).map_err(|error| format!("{error:?}"))?;
    if code != RETURNED {
        return Err(format!("返る理由の番号 {code}"));
    }
    let expected = before.wrapping_add(10);
    let (guest_word, state_word) = (word(&world.store, world.guest, AT)?, word(&world.store, world.state, 0)?);
    if (guest_word, state_word) != (expected, expected) {
        return Err(format!("ブロックが写された状態の記憶を書いていない: ホスト {guest_word:#x} 状態 {state_word:#x} (期待 {expected:#x})"));
    }
    let rest = STATE_LEN.checked_sub(4).ok_or("状態の記憶が短い")?;
    let guest = bytes(&world.store, world.guest, AT.checked_add(4).ok_or("あふれる")?, rest)?;
    let state = bytes(&world.store, world.state, 4, rest)?;
    let laid: Vec<u8> = (4..STATE_LEN).map(pattern).collect();
    if guest != laid || state != laid {
        return Err("状態の記憶の残りが写し戻されていない".to_owned());
    }
    let beyond_state = bytes(&world.store, world.state, STATE_LEN, 1)?;
    let beyond_guest = bytes(&world.store, world.guest, AT.checked_add(STATE_LEN).ok_or("あふれる")?, 1)?;
    if beyond_state != [STALE] || beyond_guest != [0] {
        return Err("状態の記憶の外まで写した".to_owned());
    }
    Ok(())
}

/// 欄が表の外か空なら、何も写さずに MISSING を返す。
#[test]
fn the_caller_answers_missing_for_an_empty_or_outside_slot() -> Outcome<()> {
    let at = i32::try_from(AT).map_err(|_| "位置が i32 に収まらない")?;
    answers_missing(|world| world.call.call(&mut world.store, (0, at, 10)).map_err(|error| format!("{error:?}")))
}

/// 呼び出し `call` は、欄 0 が表の外のときも空のときも MISSING を答え、状態の記憶を変えない。
fn answers_missing(call: impl Fn(&mut World) -> Outcome<i32>) -> Outcome<()> {
    let mut world = world()?;
    let outside = call(&mut world)?;
    world.blocks.grow(&mut world.store, 1, Ref::Func(Nullable::Null)).map_err(|error| format!("{error:?}"))?;
    let empty = call(&mut world)?;
    if (outside, empty) != (chain::MISSING, chain::MISSING) {
        return Err(format!("表の外 {outside}、空 {empty}"));
    }
    if bytes(&world.store, world.state, 0, STATE_LEN)?.iter().any(|byte| *byte != STALE) {
        return Err("欄が無いのに状態の記憶を変えた".to_owned());
    }
    Ok(())
}

/// 表の欄 `slot` に関数 `run` を置く (表が足りなければ伸ばす)。
fn place(world: &mut World, slot: u64, run: Func) -> Outcome<()> {
    let size = world.blocks.size(&world.store);
    if let Some(more) = slot.checked_add(1).and_then(|end| end.checked_sub(size)).filter(|more| *more > 0) {
        world.blocks.grow(&mut world.store, more, Ref::Func(Nullable::Null)).map_err(|error| format!("{error:?}"))?;
    }
    world.blocks.set(&mut world.store, slot, Ref::Func(Nullable::Val(run))).map_err(|error| format!("{error:?}"))
}

/// 初回呼び出しは、状態の記憶に何が残っていても EFLAGS を TF だけ、遅延したフラグを無しにして、実行量 1 でブロックを
/// 一度呼ぶ。入口で TF を見て Interpret で返るブロックには 1 を答える。
#[test]
fn the_first_call_runs_the_block_with_only_the_trap_flag() -> Outcome<()> {
    let mut world = world()?;
    let probe = world.probe;
    place(&mut world, 2, probe)?;
    let ok = world.warm.call(&mut world.store, 2).map_err(|error| format!("{error:?}"))?;
    let seen = |at: u64| word(&world.store, world.state, usize::try_from(at).unwrap_or(usize::MAX));
    let (flags, lazy, budget) = (seen(PROBE)?, seen(PROBE_LAZY)?, seen(PROBE_BUDGET)?);
    if (ok, flags, lazy, budget) != (1, sake_cpu::Flags::TF, 0, 1) {
        return Err(format!("答え {ok}、入口の EFLAGS {flags:#x}、LAZY_OP {lazy:#x}、実行量 {budget} (STALE の記憶のまま呼んだか)"));
    }
    Ok(())
}

/// TF を見ずに命令を実行して Interpret 以外で返るブロックには 0 を答える (ホストは読み込みを失敗にする)。
#[test]
fn the_first_call_answers_zero_when_the_block_runs_instructions() -> Outcome<()> {
    let mut world = world()?;
    let run = world.run;
    place(&mut world, 0, run)?;
    let ok = world.warm.call(&mut world.store, 0).map_err(|error| format!("{error:?}"))?;
    if ok != 0 {
        return Err(format!("命令を実行したブロックに {ok} を答えた"));
    }
    Ok(())
}

/// 欄が表の外か空なら、何も呼ばずに MISSING を答える。
#[test]
fn the_first_call_answers_missing_for_an_empty_or_outside_slot() -> Outcome<()> {
    answers_missing(|world| world.warm.call(&mut world.store, 0).map_err(|error| format!("{error:?}")))
}
