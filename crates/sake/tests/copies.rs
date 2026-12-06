//! 境界の費用を計数で守る (レビュー ada52fb7 §2、§4「lint で守る性質と測定で守る性質を分ける」)。
//!
//! 大きな書き込みを、ホストが少しずつ (短い転送で) 終えても、sake が確保するバイト数は書き込みの大きさに
//! 比例する分しか増えない。続きを出すたびに残りの内容を写すと、N バイトを c バイトずつ終えるホストでは
//! O(N²/c) になる (1 MiB を 4 KiB ずつで 127.5 MiB)。

#[cfg(test)]
mod copies {
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake_testkit::synth::{Arg, Call, Name, program};

    /// 書き込みの大きさ。
    const SIZE: u32 = 1 << 20;

    /// `C:\written.txt` を作り、確保した SIZE バイトを一度の WriteFile で書いて閉じる実行ファイル。
    fn writer() -> Vec<u8> {
        let call = |function, args: &[Arg]| Call { function, args: args.to_vec() };
        program(
            &[
                call("CreateFileA", &[Arg::Name(Name::Written), Arg::Value(0x4000_0000), Arg::Value(0), Arg::Value(0), Arg::Value(2), Arg::Value(0x80), Arg::Value(0)]),
                call("VirtualAlloc", &[Arg::Value(0), Arg::Value(SIZE), Arg::Value(0x3000), Arg::Value(4)]),
                call("WriteFile", &[Arg::Result(0), Arg::Result(1), Arg::Value(SIZE), Arg::Data(0), Arg::Value(0)]),
                call("CloseHandle", &[Arg::Result(0)]),
            ],
            &[],
        )
    }

    /// 一度に `chunk` バイトまで書くホストで動かしたときに確保したバイト数。書いたファイルの大きさも確かめる。
    fn allocated(chunk: Option<u32>) -> u64 {
        let exe = writer();
        let mut host = FakeHost::new(Behavior { chunk, ..Behavior::default() });
        let mut outcome = None;
        let info = allocation_counter::measure(|| outcome = Some(run(&mut host, &exe, Options::default())));
        assert_eq!(outcome.map(|outcome| outcome.end), Some(End::Exited { code: 1, exception: None }));
        assert_eq!(host.file("written.txt").map(<[u8]>::len), Some(usize::try_from(SIZE).unwrap()));
        info.bytes_total
    }

    /// 1 MiB を 4 KiB ずつ (256 回の続き) 終えても、一度で終えるときより確保が書き込みの大きさ以上には増えない。
    #[test]
    fn a_partly_completed_write_copies_its_data_once() {
        let whole = allocated(None);
        let parts = allocated(Some(4096));
        assert!(parts.saturating_sub(whole) < u64::from(SIZE), "一度で {whole} バイト、4 KiB ずつで {parts} バイト");
    }
}
