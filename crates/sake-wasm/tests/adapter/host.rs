//! 受け口の module を動かす wasmi のホスト。

use proptest::prelude::*;
use sake_cpu::exec::{Bus, MemFault};
use sake_wasm::abi::{Import, Running, SCRATCH, Span, Stored, Watch};
use sake_guestmem::backing::Backing;
use sake_guestmem::backing::Generation;
use sake_guestmem::backing::Space;
use sake_guestmem::backing::Stamp;
use sake_wasm::adapter;
use sake_wasm::float;
use wasmi::{Caller, Engine, FuncType, Instance, Linker, Memory, MemoryType, Module, Store, Val, ValType};

/// ゲストのメモリの大きさ。これより先に掛かるアクセスは失敗する。
pub(super) const RAM: u32 = 0x100;
/// 実行中のブロックの命令とする範囲。
pub(super) const CODE: Span = Span { start: 0x80, bytes: 0x10 };
pub(super) const SCRATCH_AT: usize = 64;
const _: () = assert!(SCRATCH == 64);

#[derive(Default)]
pub(super) struct Data {
    pub(super) ram: Vec<u8>,
    pub(super) state: Option<Memory>,
    /// 長さが 1・2・4 でない読み書きの数 (load_block・store_block)。
    pub(super) blocks: u32,
    /// 演算の口が演算した回数。
    pub(super) computed: u64,
    /// 直前の演算の二語目 (jit_high の答え。Node のホストと同じもの)。
    pub(super) high: i64,
    /// jit_store が受けた、書いたブロックの先頭 (状態の記憶の RUNNING)。
    pub(super) running: Vec<i32>,
}

pub(super) fn range(addr: i32, len: i32) -> Option<core::ops::Range<usize>> {
    let start = usize::try_from(addr.cast_unsigned()).ok()?;
    let end = start.checked_add(usize::try_from(len).ok()?)?;
    (end <= usize::try_from(RAM).ok()?).then_some(start..end)
}

pub(super) fn stored(ok: bool, addr: i32, len: i32) -> i32 {
    let written: Result<(), ()> = if ok { Ok(()) } else { Err(()) };
    let watch = Watch::new(&[(sake_guestmem::Page::of(0), Generation::default())]).unwrap();
    Stored::of(&written, addr.cast_unsigned(), len.cast_unsigned(), Running { span: CODE, watch }, &Unchanged).number()
}

/// 世代が変わらないメモリ (この試験は実行中のブロックの範囲だけを確かめる)。
pub(super) struct Unchanged;

impl Bus for Unchanged {
    fn load(&mut self, _: u32, _: &mut [u8]) -> Result<(), MemFault> {
        Ok(())
    }

    fn fetch(&mut self, _: u32, _: &mut [u8]) -> Result<(), MemFault> {
        Ok(())
    }

    fn store(&mut self, _: u32, _: &[u8]) -> Result<(), MemFault> {
        Ok(())
    }
}

impl Backing for Unchanged {
    fn generation(&self, _: sake_guestmem::Page) -> Generation {
        Generation::default()
    }

    fn mapping(&self, _: sake_guestmem::Page) -> sake_guestmem::backing::MapId {
        sake_guestmem::backing::MapId::default()
    }

    fn space(&self) -> Space {
        Space(0, 0)
    }

    /// 印を持たない (統括はいつも頁の世代を数え直す)。
    fn stamp(&self) -> Option<Stamp> {
        None
    }

    fn watch(&mut self, _: sake_guestmem::Page) {}

    fn unwatch(&mut self) {}

    fn watch_epoch(&self) -> u64 {
        0
    }

    /// 速い経路の表を持たない (全てのアクセスは遅い経路で答える)。
    fn fast(&self) -> Option<sake_guestmem::backing::Fast<'_>> {
        None
    }

    fn missed(&mut self, _: u32, _: bool) -> sake_guestmem::backing::Filled {
        // 表が無いので載せる所が無い。
        sake_guestmem::backing::Filled::Any
    }

    /// 表が無いので、どの頁も速い経路で書かれない。
    fn protect_code(&mut self, _: sake_guestmem::Page) -> bool {
        true
    }

    fn release_code(&mut self) {
        // 保護している頁が無い。
    }
}

pub(super) fn window(len: usize) -> core::ops::Range<usize> {
    SCRATCH_AT..SCRATCH_AT.wrapping_add(len)
}

/// 状態の記憶の受け渡しの領域 `len` バイト。
pub(super) fn scratch(caller: &Caller<'_, Data>, len: usize) -> Vec<u8> {
    let state = caller.data().state.unwrap();
    state.data(caller)[window(len)].to_vec()
}

pub(super) fn put_scratch(caller: &mut Caller<'_, Data>, bytes: &[u8]) {
    let state = caller.data().state.unwrap();
    state.data_mut(caller)[window(bytes.len())].copy_from_slice(bytes);
}

pub(super) fn instance() -> (Store<Data>, Instance, Memory) {
    let engine = Engine::default();
    let mut store = Store::new(&engine, Data { ram: vec![0; 0x100], ..Data::default() });
    let memory = Memory::new(&mut store, MemoryType::new(1, None)).unwrap();
    store.data_mut().state = Some(memory);
    let mut linker = Linker::<Data>::new(&engine);
    linker.define("env", "state", memory).unwrap();
    for import in adapter::ARITH {
        let (params, _) = import.arity();
        let ty = FuncType::new(vec![ValType::I32; usize::from(params)], [ValType::I64]);
        linker
            .func_new("sake", &adapter::host_name(import), ty, move |mut caller: Caller<'_, Data>, args: &[Val], out: &mut [Val]| {
                let args: Vec<i32> = args.iter().map(|arg| arg.i32().unwrap()).collect();
                let [low, high] = adapter::answer(import, &args);
                caller.data_mut().computed = caller.data().computed.wrapping_add(1);
                caller.data_mut().high = high;
                out[0] = Val::I64(low);
                Ok(())
            })
            .unwrap();
    }
    linker
        .func_wrap("sake", "jit_float", |mut caller: Caller<'_, Data>, op: i32, control: i32, a: i64, a_exponent: i32, b: i64, b_exponent: i32| -> i64 {
            let answer = float::answer(float::Asked { op, control }, [(a, a_exponent), (b, b_exponent)]);
            caller.data_mut().computed = caller.data().computed.wrapping_add(1);
            caller.data_mut().high = i64::from(answer.meta);
            answer.value.cast_signed()
        })
        .unwrap();
    linker.func_wrap("sake", "jit_high", |caller: Caller<'_, Data>| -> i64 { caller.data().high }).unwrap();
    linker
        .func_wrap("sake", "jit_load", |caller: Caller<'_, Data>, addr: i32, len: i32| -> i64 {
            if ![1, 2, 4].contains(&len) {
                return -1;
            }
            match range(addr, len) {
                None => 1 << 32,
                Some(at) => {
                    let mut word = [0u8; 4];
                    word[..at.len()].copy_from_slice(&caller.data().ram[at]);
                    i64::from(u32::from_le_bytes(word))
                }
            }
        })
        .unwrap();
    linker
        .func_wrap("sake", "jit_store", |mut caller: Caller<'_, Data>, addr: i32, len: i32, value: i32, running: i32| -> i32 {
            if ![1, 2, 4].contains(&len) {
                return -1;
            }
            caller.data_mut().running.push(running);
            let at = range(addr, len);
            if let Some(at) = at.clone() {
                let bytes = value.to_le_bytes();
                let size = at.len();
                caller.data_mut().ram[at].copy_from_slice(&bytes[..size]);
            }
            stored(at.is_some(), addr, len)
        })
        .unwrap();
    linker
        .func_wrap("env", "load_block", |mut caller: Caller<'_, Data>, addr: i32, len: i32| -> i32 {
            caller.data_mut().blocks = caller.data().blocks.wrapping_add(1);
            if !(0..=32).contains(&len) {
                return -1;
            }
            match range(addr, len) {
                None => 1,
                Some(at) => {
                    let bytes = caller.data().ram[at].to_vec();
                    put_scratch(&mut caller, &bytes);
                    0
                }
            }
        })
        .unwrap();
    linker
        .func_wrap("env", "store_block", |mut caller: Caller<'_, Data>, addr: i32, len: i32| -> i32 {
            caller.data_mut().blocks = caller.data().blocks.wrapping_add(1);
            if !(0..=32).contains(&len) {
                return -1;
            }
            let at = range(addr, len);
            if let Some(at) = at.clone() {
                let bytes = scratch(&caller, at.len());
                caller.data_mut().ram[at].copy_from_slice(&bytes);
            }
            stored(at.is_some(), addr, len)
        })
        .unwrap();
    let bytes = adapter::module();
    wasmparser::Validator::new().validate_all(&bytes).unwrap();
    let module = Module::new(&engine, &bytes).unwrap();
    let instance = linker.instantiate_and_start(&mut store, &module).unwrap();
    (store, instance, memory)
}

/// 受け口の `import` を呼ぶ。trap したら None。
pub(super) fn call(store: &mut Store<Data>, instance: Instance, import: Import, args: &[i32]) -> Option<Vec<i32>> {
    let func = instance.get_func(&*store, import.name()).unwrap();
    let (_, results) = import.arity();
    let params: Vec<Val> = args.iter().map(|arg| Val::I32(*arg)).collect();
    let mut out = vec![Val::I32(0); usize::from(results)];
    func.call(&mut *store, &params, &mut out).ok()?;
    Some(out.iter().map(|value| value.i32().unwrap()).collect())
}

/// 番号の引数になりやすい値と、任意の値。
pub(super) fn arg() -> impl Strategy<Value = i32> {
    prop_oneof![
        prop::sample::select(vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 15, 16, 31, 32, 33, -1]),
        any::<i32>(),
    ]
}
