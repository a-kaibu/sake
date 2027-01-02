//! 保存と再開、隣のファイル、場面の台本。

use sake_node_core::counts::Steps;

use super::program::{applied, placed, refused};
use super::*;

/// `session` を、命令の数が `at` に達する (その後の、最初の実行権の切れ目) まで進める。画面と音は [`JsHost`] が捨てるものなので、取り出して捨てる。
fn advanced<X: Executor>(mut session: Session<JsHost, X>, at: u64) -> Advanced<JsHost, X, All> {
    loop {
        while session.output().is_some() {}
        let steps = Steps(session.status().steps).left_to(Steps(at));
        match session.advance(Slice { steps, wait: Wait::Sleep }) {
            Advanced::Ended(ended) => return Advanced::Ended(ended),
            Advanced::Paused(mut paused, Pause::Budget) => {
                while paused.output().is_some() {}
                return Advanced::Paused(paused, Pause::Budget);
            }
            Advanced::Paused(paused, Pause::Backlog | Pause::Idle { .. }) => session = paused,
        }
    }
}

/// 入力の領域の実行ファイルを [`sake_run`] と同じく始め、`at` 個の命令を実行した所で実行の全体を保存し ([`Session::save`])、そこで止める。
///
/// # 契約
/// - 後: 保存を出力の領域へ書いて 0 を返す。保存する前に終わるか、保存できないか、番号が使えなければ、理由を書いて u32::MAX を返す。入力の領域は空になる @test(a_run_saved_on_node_goes_on_in_another_process) @test(a_run_that_ends_before_the_save_is_refused_on_node)
#[unsafe(no_mangle)]
pub extern "C" fn sake_save(translate: u32, step_limit: u64, speakers: u32, code_page: u32, at: u64) -> u32 {
    let saved = options(step_limit, speakers, code_page).and_then(|options| {
        let translator = target(translate)?.map(translator).transpose()?;
        placed(|program, given| {
            let options = match given {
                Some(given) => applied(given, program.exe, options)?,
                None => options,
            };
            Ok(match translator {
                Some(mut translator) => saved_at(&mut translator, program, options, at),
                None => saved_at(Reference, program, options, at),
            })
        })
        .map_err(refused)?
    });
    let Some(saved) = settled(saved) else { return u32::MAX };
    set_output_bytes(&saved);
    0
}

/// `program` を `executor` で始め、`at` 個の命令を実行した所の保存。
fn saved_at<X: Executor>(executor: X, program: Program<'_>, options: Options, at: u64) -> Result<Vec<u8>, String> {
    let ended = |ended: Ended<JsHost>| format!("error ended {:?}\n", ended.outcome.end);
    let session = match Session::start(JsHost::default(), executor, program, options, Flow::default()) {
        Started::Running(session) => session,
        Started::Ended(early) => return Err(ended(early)),
    };
    let mut session = match advanced(session, at) {
        Advanced::Paused(session, _) => session,
        Advanced::Ended(early) => return Err(ended(early)),
    };
    let saved = session.save().map_err(|error| format!("error save {error:?}\n"));
    // 止めて、開いたファイルをホストへ返す。
    drop(session.cancel());
    saved
}

/// 入力の領域の保存 ([`sake_save`] か、他のホストの [`Session::save`]) の続きを、終わるまで動かす。`translate` は [`sake_run`] と同じ。
///
/// # 契約
/// - 後: 続きを終わるまで動かし、sake_run と同じ報告 (命令の数は初めからの数) を出力の領域へ書いて終了コードを返す。開けない保存か、使えない番号なら、理由を書いて u32::MAX を返す。入力の領域は空になる @test(a_run_saved_on_node_goes_on_in_another_process) @test(a_run_that_ends_before_the_save_is_refused_on_node)
#[unsafe(no_mangle)]
pub extern "C" fn sake_open(translate: u32) -> u32 {
    let saved = INPUT.with(taken);
    MEMORY_CALLS.with(|calls| calls.set(0));
    HELPER_CALLS.with(|calls| calls.set(0));
    let ran = target(translate).and_then(|profile| {
        let Some(profile) = profile else { return Ok((resumed(Reference, &saved)?, None)) };
        let mut translator = translator(profile)?;
        let outcome = resumed(&mut translator, &saved)?;
        Ok((outcome, Some(counted(&translator))))
    });
    let Some((outcome, stats)) = settled(ran) else { return u32::MAX };
    reported(&outcome, stats)
}

/// 保存 `saved` の続きを `executor` で終わるまで動かした結果。
fn resumed<X: Executor>(executor: X, saved: &[u8]) -> Result<Outcome, String> {
    let mut session = Session::open(JsHost::default(), executor, saved, &[], Flow::default()).map_err(|(error, _)| format!("error open {error:?}\n"))?;
    loop {
        match advanced(session, u64::MAX) {
            Advanced::Paused(paused, _) => session = paused,
            Advanced::Ended(ended) => return Ok(ended.outcome),
        }
    }
}

/// 実行ファイルに添えるファイル。
#[derive(Debug)]
pub(super) struct Beside {
    /// 機械のフォントか (偽なら実行ファイルと同じディレクトリの DLL)。
    font: bool,
    /// 名前の UTF-8 のバイト数。
    name: usize,
    /// 名前に中身を続けたもの。
    bytes: Vec<u8>,
}

impl Beside {
    /// 機械のフォントか (偽なら DLL)。
    ///
    /// # 契約
    /// - 後: 足したときに機械のフォントとされたか @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
    pub(super) const fn is_font(&self) -> bool {
        self.font
    }

    /// 名前と中身。
    ///
    /// # 契約
    /// - 拒む: 名前が UTF-8 でなければ `None`
    /// - 後: 名前と、その後ろの中身 @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
    pub(super) fn parts(&self) -> Option<(&str, &[u8])> {
        let (name, bytes) = self.bytes.split_at_checked(self.name)?;
        Some((core::str::from_utf8(name).ok()?, bytes))
    }
}

/// 次の [`sake_run_scenes`] の実行ファイルに添えるファイルを一つ足し、名前 `name` バイトと中身 `len` バイトを続けて書く領域の先頭を
/// 返す (JavaScript が書く)。`font` が 0 なら実行ファイルと同じディレクトリの DLL、他なら機械のフォント。
///
/// # 契約
/// - 後: 0 で埋めた領域を持つファイルを一つ足し、その先頭を返す (次の sake_run_scenes が使って空にする) @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
#[unsafe(no_mangle)]
pub extern "C" fn sake_beside(font: u32, name: usize, len: usize) -> *mut u8 {
    BESIDE.with(|beside| {
        let mut bytes = vec![0; name];
        bytes.extend(core::iter::repeat_n(0, len));
        let at = bytes.as_mut_ptr();
        beside.borrow_mut().push(Beside { font: font != 0, name, bytes });
        at
    })
}

/// 入力の領域の実行ファイルを、体験版の場面の台本 ([`Scenes`]) に従って、仮想の時計と V8 の翻訳で動かし、台本の報告
/// ([`Scenes::report`]) を出力の領域へ書く。引数の領域 ([`sake_arguments`]) は、実行ファイルの名前・ANSI コードページの番号・画面の大きさ
/// (`1024x768` など)・台本を 0 で区切ったもの。DLL と機械のフォントは [`sake_beside`] で添える。
///
/// # 契約
/// - 後: 台本が終わるか、実行が終わるか、`step_limit` 個の命令に達するまで動かし、報告を出力の領域へ書いて 0 を返す。引数が使えなければ理由を書いて u32::MAX を返す。入力・引数・添えるファイルの領域は空になる @test(a_scene_program_on_node_reports_the_same_as_the_native_host) @test(a_scene_program_that_is_not_one_is_refused_on_node)
#[unsafe(no_mangle)]
pub extern "C" fn sake_run_scenes(step_limit: u64) -> u32 {
    let exe = INPUT.with(taken);
    let words = ARGUMENTS.with(taken);
    let beside = BESIDE.with(|beside| core::mem::take(&mut *beside.borrow_mut()));
    let (text, code) = match played(&exe, &words, &beside, step_limit) {
        Ok(report) => (report, 0),
        Err(why) => (why, u32::MAX),
    };
    set_output(&text);
    code
}

/// [`sake_run_scenes`] の中身。
///
/// # 契約
/// - 拒む: 引数が UTF-8 の四つの語でないか、名前・コードページ・画面の大きさ・台本・添えるファイルの名前のどれかが使えなければ理由 @test(a_scene_program_that_is_not_one_is_refused_on_node)
/// - 後: 動かした台本の報告 @test(a_scene_program_on_node_reports_the_same_as_the_native_host)
fn played(exe: &[u8], words: &[u8], beside: &[Beside], step_limit: u64) -> Result<String, String> {
    let words = core::str::from_utf8(words).map_err(|error| format!("引数が UTF-8 でない: {error}"))?;
    let [name, code_page, screen, program] = words.split('\0').collect::<Vec<_>>().try_into().map_err(|words: Vec<&str>| format!("引数の数が 4 でない: {}", words.len()))?;
    let name = ExeName::new(name).ok_or_else(|| format!("実行ファイルの名前 {name}"))?;
    let code_page = CodePage::from_name(code_page).ok_or_else(|| format!("コードページ {code_page}"))?;
    let screen = Screen::from_name(screen).ok_or_else(|| format!("画面の大きさ {screen}"))?;
    let scenes = Scenes::read(program)?;
    let (mut libraries, mut fonts) = (Vec::new(), Vec::new());
    for file in beside {
        let (name, bytes) = file.parts().ok_or("添えるファイルの名前が UTF-8 でない")?;
        if file.font {
            fonts.push(MachineFont { name, bytes });
        } else {
            libraries.push(Library { name, bytes: bytes.into() });
        }
    }
    let program = Program::exe(exe).with_libraries(&libraries).with_fonts(&fonts).named(name);
    let mut host = JsHost::with_scenes(scenes);
    let mut translator = translator(TargetProfile::V8)?;
    let outcome = run_program(&mut host, &mut translator, program, Options { step_limit, code_page, screen, ..Options::default() });
    host.scenes().map(|scenes| scenes.report(outcome.end.stopped(), outcome.steps)).ok_or_else(|| "場面の台本が無い".to_owned())
}
