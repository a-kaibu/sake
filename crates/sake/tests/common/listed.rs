//! 一覧 (guest/guests.toml) のゲストを、実機と同じ実行ファイルの名前と機械のフォントで動かし、実機の出力と比べる。

/// 一覧の `index` 番目のゲストを `behavior` のホストで、CI の Windows 実機と同じ実行ファイルの名前と機械のフォント
/// (Windows 実機の C:\Windows\Fonts と同じファイル、[`sake_testkit::machine_fonts`]) で動かす。
pub fn matches_windows(index: usize, behavior: sake_host_fake::Behavior) -> Result<(), String> {
    steps_matching_windows(index, behavior).map(|_steps| ())
}

/// [`matches_windows`] を確かめ、ゲストの命令の数を返す。
pub fn steps_matching_windows(index: usize, behavior: sake_host_fake::Behavior) -> Result<u64, String> {
    let guest = sake_testkit::GUESTS.get(index).ok_or("一覧に無いゲスト")?;
    let golden = guest.golden.ok_or("golden が無い")?;
    let name = sake::run::ExeName::new(guest.file).ok_or("実行ファイルの名前")?;
    with_machine_fonts(|fonts| {
        let line = sake::run::join_arguments(&guest.arguments.iter().map(|&argument| argument.to_owned()).collect::<Vec<_>>());
        let arguments = sake::run::Arguments::new(&line).ok_or("コマンド行の引数")?;
        let stdin = guest.stdin.map_or(sake::run::Stdin::Nul, |text| sake::run::Stdin::Pipe(text.as_bytes()));
        let program = sake::run::Program::exe(guest.exe).named(name).with_fonts(fonts).with_arguments(arguments).with_stdin(stdin);
        // Windows 実機 (CI) と同じく、実行ファイルは記憶域の根 (sake の C:\) にある (guest/childproc.c は自分を子として起こす)。
        let beside = [(guest.file, guest.exe)];
        super::scenario::steps_matching_windows(program, golden, guest.stderr.unwrap_or_default(), guest.exit, behavior, &beside)
    })
}

/// 機械のフォント (Windows 実機の C:\Windows\Fonts と同じファイル、[`sake_testkit::machine_fonts`]) を渡して `run` を動かす。
pub fn with_machine_fonts<T>(run: impl FnOnce(&[sake::run::MachineFont<'_>]) -> Result<T, String>) -> Result<T, String> {
    let files = sake_testkit::machine_fonts()?;
    let fonts: Vec<sake::run::MachineFont<'_>> = files.iter().map(|(name, bytes)| sake::run::MachineFont { name, bytes }).collect();
    run(&fonts)
}

/// 一覧の `name` のゲストを、CI の Windows 実機と同じ実行ファイルの名前と機械のフォントと既定の ANSI コードページ 932 で動かし、日本語版
/// Windows 実機の標準出力 (guest/<名前>.ja-golden) と比べる。
pub fn matches_japanese_windows(name: &str) -> Result<(), String> {
    japanese(name, |program, golden, guest| super::scenario::matches_windows(program, golden, guest.exit, sake_host_fake::Behavior::default()))
}

/// [`matches_japanese_windows`] を、記憶域の根にも実行ファイルを置いて確かめる (自分を子として起こすゲスト)。
pub fn restarting_matches_japanese_windows(name: &str) -> Result<(), String> {
    japanese(name, |program, golden, guest| {
        super::scenario::matches_windows_with_files(program, golden, b"", guest.exit, sake_host_fake::Behavior::default(), &[(guest.file, guest.exe)])
    })
}

/// 一覧の `name` のゲストのプログラムと日本語版 Windows 実機の出力を `compare` に渡す。
fn japanese(name: &str, compare: impl Fn(sake::run::Program<'_>, sake_testkit::JapaneseGolden, &sake_testkit::Guest) -> Result<(), String>) -> Result<(), String> {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == name).ok_or("一覧に無いゲスト")?;
    let (_, golden) = sake_testkit::JAPANESE_GOLDENS.iter().find(|(guest, _)| *guest == name).ok_or("ja-golden が無い")?;
    let file = sake::run::ExeName::new(guest.file).ok_or("実行ファイルの名前")?;
    with_machine_fonts(|fonts| compare(sake::run::Program::exe(guest.exe).named(file).with_fonts(fonts), *golden, guest))
}

/// [`matches_japanese_windows`] を、書体を割り当てて最後のエラーが 0 になった行のエラーを、変わらない値 (0x1234) に直した出力で確かめる。
pub fn cached_matches_japanese_windows(name: &str) -> Result<(), String> {
    japanese(name, |program, sake_testkit::JapaneseGolden(measured), guest| {
        let (loaded, kept) = (" error=0 covered=", " error=4660 covered=");
        let text = str::from_utf8(measured).map_err(|error| error.to_string())?;
        if text.matches(loaded).count() != 7 {
            return Err("最後のエラーが 0 になった行の数".to_owned());
        }
        let golden = sake_testkit::JapaneseGolden(text.replace(loaded, kept).into_bytes().leak());
        super::scenario::matches_windows(program, golden, guest.exit, sake_host_fake::Behavior::default())
    })
}

/// 振る舞いの性質試験 (8 回動かす) を作るゲストの、一回の命令の数の上限。参照実行器は一命令に 0.2 マイクロ秒ほどかかり、
/// CI の混んだランナーではその数倍になる。1700 万命令のゲストは、試験の上限 (.config/nextest.toml の 30 秒) をときどき超えた。
pub const MOST_STEPS: u64 = 10_000_000;

/// 実機と同じに動いたゲストの命令の数 `ran` が、性質試験で繰り返せる数に収まる。超えるゲストは二つに分ける。
pub fn short_enough(ran: Result<u64, String>) -> Result<(), String> {
    match ran? {
        steps if steps <= MOST_STEPS => Ok(()),
        steps => Err(format!("{steps} 命令は性質試験で繰り返すには多い (上限 {MOST_STEPS})。確かめる範囲を減らさずにゲストを分ける")),
    }
}
