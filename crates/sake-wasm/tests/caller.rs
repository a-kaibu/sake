//! つなぎの module (sake_wasm::chain) の呼び口 `call` の試験: wasmi の上で、ホストの記憶と状態の記憶を別に作り、
//! 呼び口の `call` がブロックの前後で状態の記憶を写し、欄が無ければ何も写さずに -1 を返すことを確かめる。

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

/// 状態の記憶の 0 の語に実行量 (の下位 32 ビット) を足して [`RETURNED`] を返すブロック。
fn block() -> Vec<u8> {
    let mut types = TypeSection::new();
    types.ty().function([ValType::I64], [ValType::I32]);
    let mut imports = ImportSection::new();
    imports.import("env", "state", EntityType::Memory(wasm_encoder::MemoryType { minimum: 1, maximum: None, memory64: false, shared: false, page_size_log2: None }));
    let mut functions = FunctionSection::new();
    functions.function(0);
    let mut exports = ExportSection::new();
    exports.export("run", ExportKind::Func, 0);
    let word = MemArg { offset: 0, align: 2, target: wasm_encoder::MemArgTarget::Memory(0), ordering: None };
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
    let mut code = CodeSection::new();
    code.function(&body);
    let mut module = wasm_encoder::Module::new();
    module.section(&types).section(&imports).section(&functions).section(&exports).section(&code);
    module.finish()
}

/// 呼び口とブロックの Instance と、二つの記憶と表。
struct World {
    store: Store<()>,
    state: Memory,
    guest: Memory,
    blocks: Table,
    call: wasmi::TypedFunc<(i32, i32, i64), i32>,
    run: Func,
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
    let state = Memory::new(&mut store, MemoryType::new(1, None)).map_err(|error| format!("{error:?}"))?;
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
    let run = block.get_func(&store, "run").ok_or("ブロックに run が無い")?;
    Ok(World { store, state, guest, blocks, call, run })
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
    let mut world = world()?;
    let at = i32::try_from(AT).map_err(|_| "位置が i32 に収まらない")?;
    let outside = world.call.call(&mut world.store, (0, at, 10)).map_err(|error| format!("{error:?}"))?;
    world.blocks.grow(&mut world.store, 1, Ref::Func(Nullable::Null)).map_err(|error| format!("{error:?}"))?;
    let empty = world.call.call(&mut world.store, (0, at, 10)).map_err(|error| format!("{error:?}"))?;
    if (outside, empty) != (chain::MISSING, chain::MISSING) {
        return Err(format!("表の外 {outside}、空 {empty}"));
    }
    if bytes(&world.store, world.state, 0, STATE_LEN)?.iter().any(|byte| *byte != STALE) {
        return Err("欄が無いのに状態の記憶を写した".to_owned());
    }
    Ok(())
}
