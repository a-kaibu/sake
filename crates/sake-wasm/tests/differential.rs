//! 差分試験: 無作為な命令の列と状態を、参照実行器 (sake-cpu の exec::run) と baseline
//! (翻訳した Wasm を Wasm の解釈器 wasmi で動かす統括) で実行し、止まる理由・実行した命令の数・
//! CPU の状態・メモリが全て等しいことを確かめる。生成した module は全て wasmparser が検証する。
//! 命令の生成が全ての命令の種類 (`Op` の全ての変種) に届くことも確かめる。

#[cfg(test)]
mod differential {
    use std::collections::BTreeSet;

    use proptest::prelude::*;
    use sake_cpu::decode::decode;
    use sake_cpu::exec::{Access, Bus, Cause, Gate, MemFault, run};
    use sake_cpu::inst::Op;
    use sake_cpu::{Cpu, Flags, Reg};
    use sake_wasm::TargetProfile;
    use sake_wasm::abi::{self, Import, STATE_LEN};
    use sake_wasm::dispatch::{Called, Engine, Translator};
    use sake_wasm::helpers;

    const CODE: u32 = 0x1000;
    const DATA: u32 = 0x3000;
    const END: u32 = 0x7000;
    const GATE: Gate = Gate { first: 0x2F00, last: 0x2FFF };

    /// CODE から DATA の手前は読み出しと実行、DATA から END の手前は読み書きができる。
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct Ram {
        bytes: Vec<u8>,
    }

    impl Ram {
        fn check(&self, addr: u32, len: usize, access: Access) -> Result<usize, MemFault> {
            for offset in 0..u32::try_from(len).unwrap() {
                let Some(at) = addr.checked_add(offset) else { return Err(MemFault { addr, access, cause: Cause::NotPresent }) };
                if !(CODE..END).contains(&at) {
                    return Err(MemFault { addr: at, access, cause: Cause::NotPresent });
                }
                let denied = match access {
                    Access::Read => false,
                    Access::Write => at < DATA,
                    Access::Execute => at >= DATA,
                };
                if denied {
                    return Err(MemFault { addr: at, access, cause: Cause::Protection });
                }
            }
            Ok(usize::try_from(addr.checked_sub(CODE).unwrap()).unwrap())
        }
    }

    impl Bus for Ram {
        fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
            let start = self.check(addr, out.len(), Access::Read)?;
            out.copy_from_slice(&self.bytes[start..start.checked_add(out.len()).unwrap()]);
            Ok(())
        }

        fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
            let start = self.check(addr, out.len(), Access::Execute)?;
            out.copy_from_slice(&self.bytes[start..start.checked_add(out.len()).unwrap()]);
            Ok(())
        }

        fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
            let start = self.check(addr, data.len(), Access::Write)?;
            self.bytes[start..start.checked_add(data.len()).unwrap()].copy_from_slice(data);
            Ok(())
        }
    }

    /// wasmi の上の実行器。
    struct Host {
        ram: Ram,
        memory: Option<wasmi::Memory>,
        fault: Option<MemFault>,
    }

    struct Wasmi {
        engine: wasmi::Engine,
        linker: wasmi::Linker<Host>,
        store: wasmi::Store<Host>,
        memory: wasmi::Memory,
        modules: usize,
    }

    fn memory_call(mut caller: wasmi::Caller<'_, Host>, load: bool, params: &[wasmi::Val], results: &mut [wasmi::Val]) {
        let addr = params[0].i32().unwrap().cast_unsigned();
        let len = usize::try_from(params[1].i32().unwrap()).unwrap();
        let memory = caller.data().memory.unwrap();
        let scratch = usize::try_from(abi::SCRATCH).unwrap();
        let mut buffer = memory.data(&caller)[scratch..scratch.checked_add(len).unwrap()].to_vec();
        let host = caller.data_mut();
        let result = if load { host.ram.load(addr, &mut buffer) } else { host.ram.store(addr, &buffer) };
        let status = match result {
            Ok(()) => 0,
            Err(fault) => {
                host.fault = Some(fault);
                1
            }
        };
        if load && status == 0 {
            memory.data_mut(&mut caller)[scratch..scratch.checked_add(len).unwrap()].copy_from_slice(&buffer);
        }
        results[0] = wasmi::Val::I32(status);
    }

    impl Wasmi {
        fn new() -> Wasmi {
            let engine = wasmi::Engine::default();
            let mut store = wasmi::Store::new(&engine, Host { ram: Ram::default(), memory: None, fault: None });
            let memory = wasmi::Memory::new(&mut store, wasmi::MemoryType::new(1, None)).unwrap();
            store.data_mut().memory = Some(memory);
            let mut linker = wasmi::Linker::new(&engine);
            linker.define("env", "state", memory).unwrap();
            for import in Import::ALL {
                let (params, results) = import.arity();
                let ty = wasmi::FuncType::new(vec![wasmi::ValType::I32; usize::from(params)], vec![wasmi::ValType::I32; usize::from(results)]);
                linker
                    .func_new("env", import.name(), ty, move |caller, params, results| {
                        let args: Vec<i32> = params.iter().map(|value| value.i32().unwrap()).collect();
                        let mut out = vec![0; results.len()];
                        match helpers::call(import, &args, &mut out) {
                            Ok(()) => {
                                for (slot, value) in results.iter_mut().zip(out) {
                                    *slot = wasmi::Val::I32(value);
                                }
                            }
                            Err(helpers::BadCall::Memory(memory)) => memory_call(caller, memory == Import::Load, params, results),
                            Err(bad) => panic!("{bad:?}"),
                        }
                        Ok(())
                    })
                    .unwrap();
            }
            Wasmi { engine, linker, store, memory, modules: 0 }
        }
    }

    impl Engine<Ram> for Wasmi {
        type Module = wasmi::Instance;
        type Error = String;

        fn instantiate(&mut self, wasm: &[u8]) -> Result<wasmi::Instance, String> {
            wasmparser::Validator::new().validate_all(wasm).map_err(|error| format!("検証: {error}"))?;
            let module = wasmi::Module::new(&self.engine, wasm).map_err(|error| error.to_string())?;
            self.modules = self.modules.checked_add(1).unwrap();
            self.linker.instantiate_and_start(&mut self.store, &module).map_err(|error| error.to_string())
        }

        fn call(&mut self, module: &wasmi::Instance, cpu: &mut Cpu, ram: &mut Ram, budget: u64) -> Result<Called, String> {
            let state = abi::encode(cpu);
            self.memory.data_mut(&mut self.store)[..STATE_LEN].copy_from_slice(&state);
            self.store.data_mut().ram = core::mem::take(ram);
            self.store.data_mut().fault = None;
            let run = module.get_typed_func::<i64, i32>(&self.store, "run").map_err(|error| error.to_string())?;
            let code = run.call(&mut self.store, i64::try_from(budget).unwrap_or(i64::MAX)).map_err(|error| error.to_string());
            *ram = core::mem::take(&mut self.store.data_mut().ram);
            let code = code?;
            let returned = abi::decode(&self.memory.data(&self.store)[..STATE_LEN], cpu).ok_or("状態が読めない")?;
            Ok(Called { code, steps: returned.steps, trap: returned.trap, fault: self.store.data().fault })
        }
    }

    /// 決まった種からの乱数。
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next().checked_rem(n).unwrap()
        }

        fn byte(&mut self) -> u8 {
            self.next().to_le_bytes()[0]
        }

        fn word(&mut self) -> u32 {
            u32::try_from(self.next() >> 32).unwrap()
        }

        /// データの領域の中を指すことの多い値。
        fn value(&mut self) -> u32 {
            match self.below(4) {
                0 => self.word(),
                1 => u32::try_from(self.below(32)).unwrap(),
                _ => DATA.checked_add(u32::try_from(self.below(u64::from(END.checked_sub(DATA).unwrap()))).unwrap()).unwrap(),
            }
        }
    }

    /// 解読できる命令一つ (接頭辞・2 バイトの命令・ModRM を偏らせる)。
    fn instruction(rng: &mut Rng) -> (Vec<u8>, Op) {
        loop {
            let mut bytes = Vec::new();
            for _ in 0..rng.below(3) {
                bytes.push([0x66, 0xF3, 0xF2, 0x64, 0x65, 0x2E, 0x3E][usize::try_from(rng.below(7)).unwrap()]);
            }
            if rng.below(4) == 0 {
                bytes.push(0x0F);
            }
            for _ in 0..12 {
                bytes.push(rng.byte());
            }
            if let Ok(inst) = decode(&bytes, CODE) {
                bytes.truncate(usize::from(inst.len));
                return (bytes, inst.op);
            }
        }
    }

    /// 命令の種類の名前。
    fn kind(op: &Op) -> &'static str {
        match op {
            Op::Alu { .. } => "Alu",
            Op::Test { .. } => "Test",
            Op::Mov { .. } => "Mov",
            Op::MovExtend { .. } => "MovExtend",
            Op::Lea { .. } => "Lea",
            Op::Xchg { .. } => "Xchg",
            Op::Unary { .. } => "Unary",
            Op::MulDiv { .. } => "MulDiv",
            Op::Imul { .. } => "Imul",
            Op::Shift { .. } => "Shift",
            Op::DoubleShift { .. } => "DoubleShift",
            Op::Bit { .. } => "Bit",
            Op::BitScan { .. } => "BitScan",
            Op::Bswap { .. } => "Bswap",
            Op::Xadd { .. } => "Xadd",
            Op::Cmpxchg { .. } => "Cmpxchg",
            Op::Setcc { .. } => "Setcc",
            Op::Cmov { .. } => "Cmov",
            Op::Push { .. } => "Push",
            Op::Pop { .. } => "Pop",
            Op::Pushad => "Pushad",
            Op::Popad => "Popad",
            Op::Pushfd => "Pushfd",
            Op::Popfd => "Popfd",
            Op::Lahf => "Lahf",
            Op::Sahf => "Sahf",
            Op::Flag(_) => "Flag",
            Op::Extend { .. } => "Extend",
            Op::SignSplit { .. } => "SignSplit",
            Op::Xlat { .. } => "Xlat",
            Op::Call { .. } => "Call",
            Op::Jmp { .. } => "Jmp",
            Op::Jcc { .. } => "Jcc",
            Op::Loop { .. } => "Loop",
            Op::Ret { .. } => "Ret",
            Op::Leave => "Leave",
            Op::Str { .. } => "Str",
            Op::Nop => "Nop",
            Op::Trap(_) => "Trap",
            Op::Into => "Into",
        }
    }

    const KINDS: usize = 40;

    /// 一つの場合: メモリ、状態、境界、実行量。
    struct Case {
        ram: Ram,
        cpu: Cpu,
        gate: Option<Gate>,
        budget: u64,
        first: Op,
    }

    fn case(seed: u64, count: usize) -> Case {
        let mut rng = Rng(seed);
        let mut ram = Ram { bytes: vec![0; usize::try_from(END - CODE).unwrap()] };
        let mut at = 0usize;
        let mut first = None;
        for _ in 0..count {
            let (bytes, op) = instruction(&mut rng);
            first.get_or_insert(op);
            let end = at.checked_add(bytes.len()).unwrap();
            if end > usize::try_from(DATA.checked_sub(CODE).unwrap()).unwrap() {
                break;
            }
            ram.bytes[at..end].copy_from_slice(&bytes);
            at = end;
        }
        for byte in &mut ram.bytes[at..] {
            *byte = rng.byte();
        }
        let mut cpu = Cpu::new(CODE);
        for reg in Reg::ALL {
            cpu.set_reg(reg, rng.value());
        }
        cpu.set_reg(Reg::Esp, DATA.checked_add(0x2000 | (rng.word() & 0x0FFC)).unwrap());
        cpu.fs_base = rng.value();
        cpu.gs_base = rng.value();
        let tf = if rng.below(16) == 0 { Flags::TF } else { 0 };
        let df = if rng.below(4) == 0 { Flags::DF } else { 0 };
        cpu.flags = Flags::from_bits((rng.word() & Flags::STATUS) | tf | df | Flags::IF);
        let gate = (rng.below(2) == 0).then_some(GATE);
        Case { ram, cpu, gate, budget: rng.below(300).checked_add(1).unwrap(), first: first.unwrap() }
    }

    /// 参照実行器と baseline で実行して比べる。
    fn compare(seed: u64, count: usize, translator: &mut Translator<Wasmi, wasmi::Instance>) -> Result<(), String> {
        let case = case(seed, count);
        let (mut cpu, mut ram) = (case.cpu, case.ram.clone());
        let expected = run(&mut cpu, &mut ram, case.gate, case.budget);
        let (mut cpu2, mut ram2) = (case.cpu, case.ram);
        let got = translator.run(&mut cpu2, &mut ram2, case.gate, case.budget).map_err(|error| format!("種 {seed}: {error:?}"))?;
        if (expected, cpu) != (got, cpu2) || ram != ram2 {
            return Err(format!("種 {seed} (最初の命令 {:?}): 参照 {expected:?} {cpu:?}、baseline {got:?} {cpu2:?}、メモリの一致 {}", case.first, ram == ram2));
        }
        Ok(())
    }

    #[test]
    fn the_generator_reaches_every_kind_of_instruction() {
        let mut rng = Rng(1);
        let mut seen = BTreeSet::new();
        for _ in 0..200_000 {
            seen.insert(kind(&instruction(&mut rng).1));
            if seen.len() == KINDS {
                return;
            }
        }
        panic!("届かなかった種類がある: {} / {KINDS} ({seen:?})", seen.len());
    }

    #[test]
    fn every_kind_of_instruction_runs_the_same_as_the_reference() {
        // 種ごとに、最初の命令の種類を集めながら、全ての種類が一度は先頭で比べられるまで続ける。
        let mut translator = Translator::new(Wasmi::new(), TargetProfile::BASELINE);
        let mut seen = BTreeSet::new();
        let mut seed = 0u64;
        while seen.len() < KINDS {
            assert!(seed < 400_000, "先頭に来なかった種類がある: {seen:?}");
            let first = case(seed, 1).first;
            if seen.insert(kind(&first)) || seed.is_multiple_of(64) {
                let mut fresh = Translator::new(Wasmi::new(), TargetProfile::BASELINE);
                compare(seed, 1, &mut fresh).unwrap();
            }
            seed += 1;
        }
        compare(seed, 1, &mut translator).unwrap();
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

        /// 無作為な命令の列でも、止まり方・命令の数・状態・メモリが参照実行器と等しい。
        #[test]
        fn random_programs_run_the_same_as_the_reference(seed in any::<u64>(), count in 1usize..48) {
            let mut translator = Translator::new(Wasmi::new(), TargetProfile::BASELINE);
            prop_assert_eq!(compare(seed, count, &mut translator), Ok(()));
        }
    }
}
