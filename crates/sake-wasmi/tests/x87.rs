//! wasmi の実行器が、x87 を使うブロックの呼び出しの前後に CPU の x87 の状態を状態の記憶と写し合う
//! (`Sync::x87`): x87 の命令の周を最適化の段で走らせた後の CPU が、参照実行器と等しい。

use sake_cpu::exec::Bus;

mod common;
use self::common::Watched;

/// コードを置く番地。
const CODE: u32 = 0x1000;
/// メモリの大きさ。
const SIZE: usize = 0x4000;

/// x87 の命令の周 (`fld1; faddp st1, st0; fld st0; fmul st0, st0; fstp st0; jmp 先頭`) を、ST0 に 1.5 を積んだ状態から
/// 一度走らせた統括で最適化の段へ上げて走らせても、x87 の状態 (レジスタ・TOP・空き・状態語) を含む CPU が参照実行器と等しい。
#[test]
fn x87_state_crosses_the_wasmi_call() {
    let code = [0xD9, 0xE8, 0xDE, 0xC1, 0xD9, 0xC0, 0xD8, 0xC8, 0xDD, 0xD8, 0xEB, 0xF4];
    let mut memory = Watched::new(SIZE);
    memory.store(CODE, &code).unwrap();
    let mut start = sake_cpu::Cpu::new(CODE);
    start.set_reg(sake_cpu::Reg::Esp, 0x3000);
    start.fpu.set_control(0x027F);
    start.fpu.push(sake_cpu::f80::F80::from_f64_bits(1.5f64.to_bits()).value);
    start.fpu.set_status_bits(sake_cpu::Masked { mask: 0x20, value: 0x20 });
    let profile = sake_wasm::TargetProfile { block_limit: sake_cpu::exec::BlockLimit::MAX, tiering: sake_wasm::Tiering::After(1), translate_after: 0, batch_after: 0, regions: sake_wasm::region::Regions::Joined };
    let mut translator = sake_wasm::dispatch::Translator::new(sake_wasmi::Wasmi::new().unwrap(), profile, sake_wasm::dispatch::Limits::DEFAULT);
    let (mut cpu, mut expected) = (start, memory.clone());
    let want = sake_cpu::exec::run(&mut cpu, &mut expected, None, 200);
    for _ in 0..3 {
        let (mut got_cpu, mut got) = (start, memory.clone());
        let ran = translator.run(&mut got_cpu, &mut got, None, 200).unwrap();
        assert_eq!((ran, got_cpu), (want, cpu));
        assert_eq!(got.bytes, expected.bytes);
    }
    assert!(translator.stats().optimized_steps > 300, "{:?}", translator.stats());
}
