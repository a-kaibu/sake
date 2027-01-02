//! Mac と Linux のコマンドを走らせる窓口。

use super::*;

/// 次の [`sake_run_mac`] か [`sake_run_linux`] か [`sake_run_scenes`] の引数の領域を `len` バイトにし、その先頭を返す (JavaScript が、実行ファイルの道と引数を 0 で区切って書く)。
///
/// # 契約
/// - 後: 引数の領域を 0 の `len` バイトにし、その先頭を返す (次の sake_run_mac か sake_run_linux か sake_run_scenes が使って空にする) @test(every_mac_program_on_node_ends_as_on_macos)
#[unsafe(no_mangle)]
pub extern "C" fn sake_arguments(len: usize) -> *mut u8 {
    ARGUMENTS.with(|arguments| fresh(arguments, len))
}

/// 次の [`sake_run_linux`] の標準入力の領域を `len` バイトにし、その先頭を返す (JavaScript が全てのバイトを書く)。
///
/// # 契約
/// - 後: 標準入力の領域を 0 の `len` バイトにし、その先頭を返す (次の sake_run_linux が使って空にする) @test(every_linux_program_on_node_ends_as_the_reference)
#[unsafe(no_mangle)]
pub extern "C" fn sake_standard_input(len: usize) -> *mut u8 {
    STANDARD_INPUT.with(|bytes| fresh(bytes, len))
}

/// 次の [`sake_run_linux`] の環境変数の領域を `len` バイトにし、その先頭を返す (JavaScript が、`<名前>=<値>` を 0 で区切って書く)。
///
/// # 契約
/// - 後: 環境変数の領域を 0 の `len` バイトにし、その先頭を返す (次の sake_run_linux が使って空にする) @test(a_dynamic_linux_program_runs_from_a_mounted_folder)
#[unsafe(no_mangle)]
pub extern "C" fn sake_environment(len: usize) -> *mut u8 {
    ENVIRONMENT.with(|bytes| fresh(bytes, len))
}

/// 領域 `region` を 0 の `len` バイトにし、その先頭を返す。
pub(super) fn fresh(region: &RefCell<Vec<u8>>, len: usize) -> *mut u8 {
    let mut region = region.borrow_mut();
    region.clear();
    region.resize(len, 0);
    region.as_mut_ptr()
}

/// 領域 `region` のバイトを取り出し、空にする。
pub(super) fn taken(region: &RefCell<Vec<u8>>) -> Vec<u8> {
    core::mem::take(&mut *region.borrow_mut())
}

/// 呼び出しの数を 0 に戻し、入力の領域の実行ファイルと、引数の領域を取り出す。
fn command() -> (Vec<u8>, Vec<u8>) {
    MEMORY_CALLS.with(|calls| calls.set(0));
    HELPER_CALLS.with(|calls| calls.set(0));
    (INPUT.with(taken), ARGUMENTS.with(taken))
}

/// 番号 `translate` の、64 ビットの翻訳の形。
fn wide_profile(translate: u32) -> Result<Option<Profile>, String> {
    match translate {
        0 => Ok(None),
        1 => Ok(Some(Profile::OPTIMIZING)),
        2 => Ok(Some(Profile { translate_after: 0, ..Profile::OPTIMIZING })),
        _ => Err(format!("error translate {translate}\n")),
    }
}

/// CPU `I` の翻訳を、V8 で `profile` の形で動かす実行器。
pub(super) fn wide_translator<I: Arch>(profile: Profile) -> Result<WideJit<I, JsEngine<Addr64>>, String> {
    let engine = JsEngine::wide::<I>().map_err(|error| format!("error {error}\n"))?;
    Ok(WideJit(WideTranslator::new(engine, profile, Limits::DEFAULT)))
}

/// 64 ビットの翻訳の数と、置いているブロックの数とバイト数。
pub(super) fn wide_counts<I: Arch>(jit: &WideJit<I, JsEngine<Addr64>>) -> Counts {
    Counts { stats: jit.0.stats(), blocks: jit.0.blocks(), bytes: jit.0.bytes() }
}

/// 動かせなかったなら、誤りの報告を出力の領域へ書く。
pub(super) fn settled<T>(ran: Result<T, String>) -> Option<T> {
    match ran {
        Ok(ran) => Some(ran),
        Err(error) => {
            set_output(&error);
            None
        }
    }
}

/// 終わったコマンドの報告を出力の領域へ書く。
fn report_command<E: core::fmt::Debug>(end: &E, steps: u64, stats: Option<Counts>) {
    let mut text = format!("end {end:?}\nsteps {steps}\nmemory_calls {}\nhelper_calls {}\n", MEMORY_CALLS.with(Cell::get), HELPER_CALLS.with(Cell::get));
    text.push_str(&stats_lines(stats));
    set_output(&text);
}

/// シグナルで終わったコマンドの終了コード (シェルと同じ、128 と番号の和)。
#[flux_rs::spec(fn(number: u8) -> u32[128 + number])]
fn signaled(number: u8) -> u32 {
    u32::from(number).saturating_add(128)
}

/// 入力の領域の Mac の実行ファイル (静的リンクの x86-64) を、`translate` が 1 なら製品の形の V8 の翻訳で、2 なら初めて実行する
/// ときから全てを訳す V8 の翻訳で、0 なら参照実行器で、最大 `step_limit` 個の命令まで動かす。
///
/// # 契約
/// - 後: 直前の sake_arguments の道と引数で動かし、報告を出力の領域へ書いて終了コード (シグナルなら 128 + 番号、他は u32::MAX) を返す。入力と引数の領域は空になる。`translate` が 0・1・2 でなければ誤りの報告を書いて u32::MAX @test(every_mac_program_on_node_ends_as_on_macos) @test(a_mac_loop_on_node_stays_translated)
#[unsafe(no_mangle)]
pub extern "C" fn sake_run_mac(translate: u32, step_limit: u64) -> u32 {
    let (exe, words) = command();
    let mut arguments: Vec<&[u8]> = Vec::new();
    for word in words.split(|byte| *byte == 0) {
        arguments.push(word);
    }
    let contents = Contents { path: arguments.first().copied().absent_default(Absent::Empty), arguments: &arguments, environment: &[] };
    let options = mac::Options { step_limit, ..mac::Options::default() };
    let mut host = JsHost::default();
    let mut input = JsInput::new(STANDARD_INPUT.with(taken));
    let mut files = match home::files() {
        Ok(files) => files,
        Err(error) => {
            set_output(&format!("error files {error:?}\n"));
            return u32::MAX;
        }
    };
    let ran = wide_profile(translate).and_then(|profile| {
        let Some(profile) = profile else { return Ok((mac::run(&mut host, &mut input, &mut Reference, &mut files, &exe, contents, options), None)) };
        let mut translator = wide_translator::<X64>(profile)?;
        let outcome = mac::run(&mut host, &mut input, &mut translator, &mut files, &exe, contents, options);
        Ok((outcome, Some(wide_counts(&translator))))
    });
    let Some((outcome, stats)) = settled(ran) else { return u32::MAX };
    report_command(&outcome.end, outcome.steps, stats);
    match outcome.end {
        MacEnd::Exited(code) => u32::from(code),
        MacEnd::Signaled(signal) => signaled(signal.number()),
        MacEnd::Refused(_) | MacEnd::ArgumentsTooLong | MacEnd::Unsupported(_) | MacEnd::Aborted(_) | MacEnd::Host(_) => u32::MAX,
    }
}

/// Linux のコマンドの識別。普通の利用者 (1000) の、最初のプロセスの子。
const LINUX_IDENTITY: linux::Identity = linux::Identity { user: 1000, group: 1000, process: 2, parent: 1, process_group: 1, session: 1 };

/// Linux の実行ファイル `exe` を、CPU `abi` の実行器で動かす。
#[flux_rs::spec(fn(u32, Abi, &[u8], &mut JsInput, linux::Contents, LinuxOptions) -> Result<(LinuxOutcome, Option<Counts>), String>)]
fn run_linux(translate: u32, abi: Abi, exe: &[u8], input: &mut JsInput, contents: linux::Contents<'_>, options: LinuxOptions) -> Result<(LinuxOutcome, Option<Counts>), String> {
    let mut host = JsHost::default();
    let host = &mut host;
    // Linux のコマンドは長く数えてから訳す。初めから全てを訳す形 (`translate_after` が 0) はそのままにする。
    let profile = wide_profile(translate)?.map(|profile| if profile.translate_after == 0 { profile } else { Profile::V8_LINUX });
    let disk = &mut linux_home(contents.identity, host.wall(), Executable { name: contents.path, contents: exe }, crate::host::JsOrigin).map_err(|error| format!("error files {error:?}\n"))?;
    mounting::place(disk)?;
    Ok(match (abi, profile) {
        (Abi::I386, None) => (sake_linux::run::run(host, input, disk, I386::new(&mut Reference), contents, options), None),
        (Abi::I386, Some(wide)) => {
            let profile = if wide.translate_after == 0 { TargetProfile::OPTIMIZED_AT_ONCE } else { TargetProfile::V8_LINUX };
            let mut translator = sake_jit::Jit(Translator::new(JsEngine::new(), profile, Limits::DEFAULT));
            let outcome = super::translations::keeping(&mut translator, |translator| sake_linux::run::run(host, input, disk, I386::new(translator), contents, options));
            (outcome, Some(narrow_counts(&translator)))
        }
        (Abi::X64, None) => (sake_linux::run::run(host, input, disk, X64Machine::new(&mut Reference), contents, options), None),
        (Abi::X64, Some(profile)) => {
            let mut translator = wide_translator::<sake_ssa::x64::X64>(profile)?;
            let outcome = super::translations::keeping(&mut translator, |translator| sake_linux::run::run(host, input, disk, X64Machine::new(translator), contents, options));
            (outcome, Some(wide_counts(&translator)))
        }
        (Abi::Arm64, None) => (sake_linux::run::run(host, input, disk, Arm64::new(&mut Reference), contents, options), None),
        (Abi::Arm64, Some(profile)) => {
            let mut translator = wide_translator::<sake_ssa::arm64::Arm64>(profile)?;
            let outcome = super::translations::keeping(&mut translator, |translator| sake_linux::run::run(host, input, disk, Arm64::new(translator), contents, options));
            (outcome, Some(wide_counts(&translator)))
        }
    })
}

/// 入力の領域の Linux の実行ファイル (静的リンクの i386・x86-64・Arm64。CPU は ELF の見出しで選ぶ) を、`translate` が 1 なら製品の形の
/// V8 の翻訳で、2 なら初めて実行するときから全てを訳す V8 の翻訳で、0 なら参照実行器で、最大 `step_limit` 個の命令まで動かす。
///
/// # 契約
/// - 後: 直前の sake_arguments の道と引数、sake_standard_input の標準入力で動かし、報告を出力の領域へ書いて終了コード (シグナルなら 128 + 番号、他は u32::MAX) を返す。三つの領域は空になる。`translate` が 0・1・2 でないか、動かせる CPU の ELF でなければ誤りの報告を書いて u32::MAX @test(every_linux_program_on_node_ends_as_the_reference) @test(other_files_on_node_are_refused)
#[unsafe(no_mangle)]
pub extern "C" fn sake_run_linux(translate: u32, step_limit: u64) -> u32 {
    let (exe, words) = command();
    let mut input = JsInput::new(STANDARD_INPUT.with(taken));
    let mut owned = Vec::new();
    for word in words.split(|byte| *byte == 0) {
        // 0 で区切った語の中に 0 は無いので、どの語も作れる。
        owned.extend(CString::new(word));
    }
    let mut arguments = Vec::new();
    for word in &owned {
        arguments.push(word.as_c_str());
    }
    let given = ENVIRONMENT.with(taken);
    let mut named = Vec::new();
    for word in given.split(|byte| *byte == 0).filter(|word| !word.is_empty()) {
        named.extend(CString::new(word));
    }
    let mut environment = Vec::new();
    for word in &named {
        environment.push(word.as_c_str());
    }
    let contents = linux::Contents { path: arguments.first().copied().absent_default(Absent::Empty), arguments: &arguments, environment: &environment, identity: LINUX_IDENTITY };
    let options = LinuxOptions { step_limit, ..LinuxOptions::default() };
    let ran = sake_linux::elf::machine(&exe).ok_or_else(|| "error 動かせる CPU の ELF でない\n".to_owned()).and_then(|abi| run_linux(translate, abi, &exe, &mut input, contents, options));
    let Some((outcome, stats)) = settled(ran) else { return u32::MAX };
    report_command(&outcome.end, outcome.steps, stats);
    match outcome.end {
        LinuxEnd::Exited(code) => u32::from(code),
        LinuxEnd::Signaled(signal) => signaled(signal.number()),
        LinuxEnd::Unsupported(_) | LinuxEnd::BadImage(_) | LinuxEnd::ArgumentsTooLong | LinuxEnd::Aborted(_) | LinuxEnd::Host(_) => u32::MAX,
    }
}
