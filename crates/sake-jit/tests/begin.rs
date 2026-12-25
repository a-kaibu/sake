//! 実行の始まり ([`Executor::begin`]): 前の実行のために置いた翻訳を全て捨ててから、新しい実行の領域を返す。

#[cfg(test)]
mod begin {
    use sake::end::End;
    use sake::run::{Executor, Options};
    use sake_windows::run_with;
    use sake_host_fake::{Behavior, FakeHost};
    use sake_wasm::TargetProfile;
    use sake_wasm::dispatch::{Limits, Translator};

    /// 一度走らせた統括は翻訳を置いているが、次の実行を始めると一つも置いていない (前の実行のメモリで
    /// 訳したコードを次の実行が使わない)。
    #[test]
    fn a_new_run_begins_without_the_blocks_of_the_last_run() {
        let mut jit = sake_jit::Jit(Translator::new(sake_wasmi::Wasmi::new().unwrap(), TargetProfile::BASELINE, Limits::DEFAULT));
        let exe = sake_testkit::synth::program_after(&[0xB8, 7, 0, 0, 0], &[], &[]);
        let outcome = run_with(&mut FakeHost::new(Behavior::default()), &mut jit, &exe, Options::default());
        assert_eq!(outcome.end, End::Exited { code: 7, exception: None });
        assert!(jit.blocks() > 0 && jit.bytes() > 0, "翻訳していない");
        let _region = jit.begin();
        assert_eq!((jit.blocks(), jit.bytes()), (0, 0));
    }
}
