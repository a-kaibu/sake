//! sake-wasmi: 翻訳したブロック ([`sake_wasm`]) を Wasm の解釈器 wasmi で動かす実行器
//! ([`sake_wasm::dispatch::Engine`] の実装)。
//!
//! メモリの import (`load`・`store`) は、呼び出しを中断して返り ([`wasmi`] の再開できる
//! 呼び出し)、ここでゲストのメモリ (`Bus`) で答えてから再開する。ゲストのメモリを wasmi の
//! 記憶に預けないので、どんな寿命の `Bus` でも動かせる。演算の import は
//! [`sake_wasm::helpers::call`] がその場で答える。読み込む module は全て wasmparser で検証する。

use core::fmt;

use sake_cpu::Cpu;
use sake_cpu::exec::{Bus, MemFault};
use sake_wasm::abi::{self, Import, SCRATCH, STATE_LEN, Span, Stored};
use sake_wasm::dispatch::{Called, Engine};
use sake_wasm::helpers::{self, BadCall};
pub use wasmi::Instance;
use wasmi::{Caller, Error, FuncType, Linker, Memory, MemoryType, Module, Store, TypedResumableCall, Val, ValType};

/// 中断して答えるメモリのアクセス。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Access {
    load: bool,
    addr: u32,
    len: u32,
}

impl fmt::Display for Access {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:#x} {}", if self.load { "load" } else { "store" }, self.addr, self.len)
    }
}

impl core::error::Error for Access {}

impl wasmi::errors::HostError for Access {}

/// 実行器の失敗。
#[derive(Debug)]
pub enum Failure {
    /// 生成した module が検証を通らない。
    Invalid(String),
    /// wasmi の失敗 (読み込み・実行の中のトラップ)。
    Wasmi(Error),
    /// import の呼び出しが約束に合わない。
    BadCall(BadCall),
    /// 状態の記憶が読めない。
    State,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Failure {
        Failure::Wasmi(error)
    }
}

impl From<wasmi::errors::LinkerError> for Failure {
    fn from(error: wasmi::errors::LinkerError) -> Failure {
        Failure::Wasmi(Error::from(error))
    }
}

/// wasmi の上の実行器。
pub struct Wasmi {
    engine: wasmi::Engine,
    linker: Linker<()>,
    store: Store<()>,
    memory: Memory,
}

/// `value` を i32 として読む。
fn int(value: &Val) -> Result<i32, Error> {
    value.i32().ok_or_else(|| Error::new("i32 でない引数"))
}

fn arith(import: Import, params: &[Val], results: &mut [Val]) -> Result<(), Error> {
    let args = params.iter().map(int).collect::<Result<Vec<i32>, Error>>()?;
    let mut out = vec![0; results.len()];
    helpers::call(import, &args, &mut out).map_err(|bad| Error::new(format!("{bad:?}")))?;
    for (slot, value) in results.iter_mut().zip(out) {
        *slot = Val::I32(value);
    }
    Ok(())
}

fn suspend(load: bool, params: &[Val]) -> Result<(), Error> {
    let [addr, len] = params else { return Err(Error::new("メモリの import の引数の数")) };
    let len = u32::try_from(int(len)?).map_err(|_| Error::new("負の長さ"))?;
    Err(Error::host(Access { load, addr: int(addr)?.cast_unsigned(), len }))
}

impl Wasmi {
    /// 空の実行器。
    ///
    /// # Errors
    ///
    /// wasmi が記憶や import を作れない。
    pub fn new() -> Result<Wasmi, Failure> {
        let engine = wasmi::Engine::default();
        let mut store = Store::new(&engine, ());
        let memory = Memory::new(&mut store, MemoryType::new(1, None))?;
        let mut linker = Linker::new(&engine);
        linker.define("env", "state", memory)?;
        for import in Import::ALL {
            let (params, results) = import.arity();
            let ty = FuncType::new(vec![ValType::I32; usize::from(params)], vec![ValType::I32; usize::from(results)]);
            linker.func_new("env", import.name(), ty, move |_: Caller<'_, ()>, params: &[Val], results: &mut [Val]| match import {
                Import::Load => suspend(true, params),
                Import::Store => suspend(false, params),
                Import::Add
                | Import::Sub
                | Import::Logic
                | Import::Inc
                | Import::Dec
                | Import::Neg
                | Import::Shift
                | Import::DoubleShift
                | Import::MulDiv
                | Import::ImulTruncating
                | Import::BitScan
                | Import::BitTest
                | Import::Cond
                | Import::Popped
                | Import::Pushed => arith(import, params, results),
            })?;
        }
        Ok(Wasmi { engine, linker, store, memory })
    }

    fn scratch(&self, len: u32) -> Result<core::ops::Range<usize>, Failure> {
        let start = usize::try_from(SCRATCH).map_err(|_| Failure::State)?;
        let end = start.checked_add(usize::try_from(len).map_err(|_| Failure::State)?).ok_or(Failure::State)?;
        if end > self.memory.data(&self.store).len() {
            return Err(Failure::State);
        }
        Ok(start..end)
    }

    /// 中断したアクセスにゲストのメモリで答え、`store` の結果を返す。
    fn answer<B: Bus>(&mut self, access: Access, bus: &mut B, code: Span, fault: &mut Option<MemFault>) -> Result<i32, Failure> {
        let range = self.scratch(access.len)?;
        let written = if access.load {
            let mut buffer = vec![0; range.len()];
            let read = bus.load(access.addr, &mut buffer);
            if read.is_ok() {
                self.memory.data_mut(&mut self.store).get_mut(range).ok_or(Failure::State)?.copy_from_slice(&buffer);
            }
            read
        } else {
            let buffer = self.memory.data(&self.store).get(range).ok_or(Failure::State)?.to_vec();
            bus.store(access.addr, &buffer)
        };
        if let Err(error) = written {
            *fault = Some(error);
        }
        Ok(if access.load { i32::from(written.is_err()) } else { Stored::of(&written, access.addr, access.len, code).number() })
    }
}

impl<B: Bus> Engine<B> for Wasmi {
    type Module = Instance;
    type Error = Failure;

    fn instantiate(&mut self, wasm: &[u8]) -> Result<Instance, Failure> {
        wasmparser::Validator::new().validate_all(wasm).map_err(|error| Failure::Invalid(error.to_string()))?;
        let module = Module::new(&self.engine, wasm)?;
        Ok(self.linker.instantiate_and_start(&mut self.store, &module)?)
    }

    fn call(&mut self, module: &Instance, cpu: &mut Cpu, bus: &mut B, budget: u64, code: Span) -> Result<Called, Failure> {
        let state = abi::encode(cpu);
        self.memory.data_mut(&mut self.store).get_mut(..STATE_LEN).ok_or(Failure::State)?.copy_from_slice(&state);
        let run = module.get_typed_func::<i64, i32>(&self.store, "run")?;
        let mut fault = None;
        let mut call = run.call_resumable(&mut self.store, i64::try_from(budget).unwrap_or(i64::MAX))?;
        let number = loop {
            match call {
                TypedResumableCall::Finished(number) => break number,
                TypedResumableCall::HostTrap(trap) => {
                    let access = *trap.host_error().downcast_ref::<Access>().ok_or(Failure::State)?;
                    let status = self.answer(access, bus, code, &mut fault)?;
                    call = trap.resume(&mut self.store, &[Val::I32(status)])?;
                }
                TypedResumableCall::OutOfFuel(_) => return Err(Failure::State),
            }
        };
        let returned = abi::decode(self.memory.data(&self.store).get(..STATE_LEN).ok_or(Failure::State)?, cpu).ok_or(Failure::State)?;
        Ok(Called { code: number, steps: returned.steps, trap: returned.trap, fault })
    }
}
