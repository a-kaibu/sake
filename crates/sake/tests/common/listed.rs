//! 一覧 (guest/guests.toml) のゲストを、実機と同じ実行ファイルの名前と機械のフォントで動かし、実機の出力と比べる。

use sake_windows::Run;

type Files = Vec<(&'static str, Vec<u8>)>;

/// 一つの試験が持つ、初めて借りるときに検めた機械のフォント。実行の状態は持たない。
#[derive(Default)]
struct MachineFonts(std::cell::OnceCell<Result<Files, String>>);

impl MachineFonts {
    /// 検めたフォントの中身を読み取り専用で貸す。
    fn with<T>(&self, run: impl FnOnce(&[sake::run::MachineFont<'_>]) -> Result<T, String>) -> Result<T, String> {
        self.with_loaded(sake_testkit::machine_fonts, run)
    }

    fn with_loaded<T>(&self, load: impl FnOnce() -> Result<Files, String>, run: impl FnOnce(&[sake::run::MachineFont<'_>]) -> Result<T, String>) -> Result<T, String> {
        let files = self.0.get_or_init(load).as_ref().map_err(Clone::clone)?;
        super::machine_fonts::with_files(files, run)
    }
}

/// 一覧の `index` 番目のゲストを `behavior` のホストで、CI の Windows 実機と同じ実行ファイルの名前と機械のフォント
/// (Windows 実機の C:\Windows\Fonts と同じファイル、[`sake_testkit::machine_fonts`]) で動かす。
pub fn matches_windows(index: usize, behavior: sake_host_fake::Behavior) -> Result<(), String> {
    steps_matching_windows(index, behavior).map(|_steps| ())
}

/// [`matches_windows`] を確かめ、ゲストの命令の数を返す。
pub fn steps_matching_windows(index: usize, behavior: sake_host_fake::Behavior) -> Result<u64, String> {
    steps_with_fonts(index, behavior, &MachineFonts::default())
}

/// 試験の中で、検めた同じフォントの中身を貸してゲストを動かす。
fn steps_with_fonts(index: usize, behavior: sake_host_fake::Behavior, fonts: &MachineFonts) -> Result<u64, String> {
    let guest = sake_testkit::GUESTS.get(index).ok_or("一覧に無いゲスト")?;
    let golden = guest.golden.ok_or("golden が無い")?;
    let name = sake::run::ExeName::new(guest.file).ok_or("実行ファイルの名前")?;
    fonts.with(|fonts| {
        let line = sake::run::join_arguments(&guest.arguments.iter().map(|&argument| argument.to_owned()).collect::<Vec<_>>());
        let arguments = sake::run::Arguments::new(&line).ok_or("コマンド行の引数")?;
        let stdin = guest.stdin.map_or(sake::run::Stdin::Nul, |text| sake::run::Stdin::Pipe(text.as_bytes()));
        let program = sake::run::Program::exe(guest.exe).named(name).with_fonts(fonts).with_arguments(arguments).with_stdin(stdin);
        // Windows 実機 (CI) と同じく、実行ファイルは記憶域の根 (sake の C:\) にある (guest/childproc.c は自分を子として起こす)。
        let beside = [(guest.file, guest.exe)];
        let code_page = if guest.codepage == 932 { sake::run::CodePage::Japanese } else { sake::run::CodePage::Western };
        let stderr = guest.stderr.unwrap_or_default();
        match super::apart::listed(guest.name)? {
            Some(apart) => super::scenario::steps_matching_windows(program, super::apart::Apart { golden, code_page, apart }, stderr, guest.exit, behavior, &beside),
            None if guest.compat => super::scenario::steps_matching_windows(program, (golden, code_page, sake::run::OpenGl::Driver), stderr, guest.exit, behavior, &beside),
            None if guest.undrawn_menus => super::scenario::steps_matching_windows(program, (golden, code_page, sake::run::PopupMenus::Undrawn), stderr, guest.exit, behavior, &beside),
            None => super::scenario::steps_matching_windows(program, (golden, code_page), stderr, guest.exit, behavior, &beside),
        }
    })
}

/// 振る舞いの性質試験 (8 回動かす) を作るゲストの、一回の命令の数の上限。参照実行器は一命令に 0.2 マイクロ秒ほどかかり、
/// CI の混んだランナーではその数倍になる。1700 万命令のゲストは、試験の上限 (.config/nextest.toml の 30 秒) をときどき超えた。
const MOST_STEPS: u64 = 10_000_000;

/// 実機と同じに動いたゲストの命令の数 `ran` が、性質試験で繰り返せる数に収まる。超えるゲストは二つに分ける。
pub fn short_enough(ran: Result<u64, String>) -> Result<(), String> {
    match ran? {
        steps if steps <= MOST_STEPS => Ok(()),
        steps => Err(format!("{steps} 命令は性質試験で繰り返すには多い (上限 {MOST_STEPS})。確かめる範囲を減らさずにゲストを分ける")),
    }
}

/// 上限を一つ超えた数を拒み、上限と、実機と違ったという誤りはそのまま返す。
#[test]
fn a_guest_too_long_to_repeat_is_refused() {
    assert_eq!(short_enough(Ok(MOST_STEPS)), Ok(()));
    assert!(short_enough(Ok(MOST_STEPS + 1)).is_err());
    assert_eq!(short_enough(Err("違う".to_owned())), Err("違う".to_owned()));
}

/// 測った一覧の全てを出すと決めない機械では、GDI+ の機械の集まりが並べる族は、受け取ったフォントのファイルに面の有る族だけで、測った行のまま同じ順に並ぶこと。
#[test]
fn the_supplied_fonts_are_the_installed_families() {
    let guest = sake_testkit::GUESTS.iter().find(|guest| guest.name == "gdiplist").unwrap();
    let golden = include_str!("../../../../guest/gdiplist.ja-golden");
    let listed = |text: &str| text.lines().filter(|line| line.starts_with("family ")).map(str::to_owned).collect::<Vec<_>>();
    let families = ["Meiryo", "Meiryo UI", "MS Gothic", "MS PGothic", "MS UI Gothic", "Microsoft Sans Serif", "Segoe UI", "Verdana"].map(|name| name.bytes().fold(String::from("family "), |line, byte| format!("{line}00{byte:02x}")) + " ");
    let shown = super::machine_fonts::with_machine_fonts(|fonts| {
        let mut host = sake_host_fake::FakeHost::new(sake_host_fake::Behavior::default());
        host.run(sake::run::Program::exe(guest.exe).with_fonts(fonts), sake::run::Options { code_page: sake::run::CodePage::Japanese, ..sake::run::Options::default() });
        Ok(listed(&String::from_utf8_lossy(host.stdout())))
    });
    let expected: Vec<String> = listed(golden).into_iter().filter(|line| families.iter().any(|family| line.starts_with(family))).collect();
    assert_eq!(expected.len(), 8);
    assert_eq!(shown, Ok(expected));
}

/// 一覧の `index` 番目のゲストが、無作為な 8 通りの振る舞いを `fit` で合わせたホストで実機と同じに動く (性質試験の仕掛けはゲストの数だけ作らず、ここで一度だけ作る)。
pub fn any_working_host_matches_windows(index: usize, fit: fn(sake_host_fake::Behavior) -> sake_host_fake::Behavior) {
    use proptest::prelude::*;
    let fonts = MachineFonts::default();
    proptest!(ProptestConfig { cases: 8, ..ProptestConfig::default() }, |(behavior in super::behaviors::behaviors())| {
        prop_assert_eq!(steps_with_fonts(index, fit(behavior), &fonts).map(|_steps| ()), Ok(()));
    });
}

#[test]
fn a_fixture_loads_once_and_lends_the_same_bytes() {
    let fixture = MachineFonts::default();
    let loads = std::cell::Cell::new(0u32);
    for _ in 0..8 {
        let result = fixture.with_loaded(|| {
            loads.set(loads.get().checked_add(1).unwrap());
            Ok(vec![("first", vec![0, 255]), ("second", vec![7])])
        }, |fonts| {
            assert_eq!(fonts.len(), 2);
            assert_eq!((fonts[0].name, fonts[0].bytes), ("first", &[0u8, 255][..]));
            assert_eq!((fonts[1].name, fonts[1].bytes), ("second", &[7u8][..]));
            Ok(())
        });
        assert_eq!(result, Ok(()));
    }
    assert_eq!(loads.get(), 1);
    assert_eq!(MachineFonts::default().with_loaded(|| Ok(vec![]), |fonts| Ok(fonts.len())), Ok(0));
}

#[test]
fn a_failed_fixture_never_runs_a_guest() {
    let fixture = MachineFonts::default();
    assert_eq!(fixture.with_loaded(|| Err("bad font".to_owned()), |_| Ok(1)), Err("bad font".to_owned()));
    assert_eq!(fixture.with_loaded(|| Ok(vec![]), |_| Ok(1)), Err("bad font".to_owned()));
}

#[test]
fn measured_font_fixture_owner_abba() {
    // 両方とも同じ、検めたフォントを受け取る。計時の前に一度だけ読む。
    let expected = sake_testkit::machine_fonts().unwrap();
    assert_eq!(expected.len(), 11);
    let bytes: usize = expected.iter().map(|(_, bytes)| bytes.len()).sum();
    assert_eq!(bytes, 20_669_376);
    let compare = |fonts: &[sake::run::MachineFont<'_>]| -> Result<(), String> {
        assert_eq!(fonts.len(), expected.len());
        for (font, (name, bytes)) in fonts.iter().zip(&expected) {
            assert!(font.name == *name && font.bytes == bytes.as_slice());
        }
        Ok(())
    };
    for shared in [false, true, true, false] {
        let began = std::time::Instant::now();
        let owner = MachineFonts::default();
        for _ in 0..8 {
            let result = if shared { owner.with(compare) } else { super::machine_fonts::with_machine_fonts(compare) };
            assert_eq!(result, Ok(()));
        }
        drop(owner);
        let elapsed = began.elapsed();
        let loads = if shared { 1usize } else { 8 };
        println!("font-fixture shared={shared} reads={} bytes={} elapsed_us={}", expected.len().checked_mul(loads).unwrap(), bytes.checked_mul(loads).unwrap(), elapsed.as_micros());
    }
}
