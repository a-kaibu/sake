//! コマンドの引数。
//!
//! 使い方は [`HELP`]。

use core::num::NonZeroU64;
use std::path::PathBuf;

use sake::run::{CodePage, Screen};

use crate::report::Weight;

/// 使い方。
pub const HELP: &str = "使い方:
  sake prof run <実行ファイル> [-o <記録>] [計測の選択肢] [--root <ディレクトリ>] [--steps <上限>] [--codepage <932|1252>] [--screen <1024x768|800x600|1280x720>] [--bench|--input <入力の台本>|--scenes <場面の台本> --shots <置くディレクトリ>] [--record <sake の記録>] [--virtual-clock]
  sake prof replay <実行ファイル> <sake の記録> [-o <記録>] [計測の選択肢] [--cross]
  sake prof top <記録> [--by <time|steps|bytes|allocs|calls>] [--kind <段|API|kome|ゲスト|入口|参照実行>] [-n <行>]
  sake prof folded <記録> [--by <…>]
  sake prof flame <記録> [-o <HTML>] [--title <題>]
  sake prof report <記録> [-o <HTML>] [--title <題>]
  sake prof triage <記録> [-n <一覧ごとの行>]
  sake prof summary <記録>
  sake prof diff <旧の記録> <新の記録> [--by <…>] [-n <行>]
  sake prof fetch <探す語> [--list] [--refresh] [--cache <ディレクトリ>]
計測の選択肢: [--engine <reference|baseline|optimizing>] [--every <命令の数>|--no-guest] [--args <モジュール!名前,…>] [--args-limit <一つの API の回数>] [--fonts <機械のフォントのディレクトリ>]";

/// 標本の既定の間隔 (命令の数)。
pub const DEFAULT_EVERY: u64 = 10_000;
/// 表の既定の行数。
pub const DEFAULT_ROWS: usize = 30;
/// 記録の既定の名前。
pub const DEFAULT_PROFILE: &str = "sake.sakeprof";
/// 枠の種類の印。
pub const KINDS: [&str; 6] = ["段", "API", "kome", "ゲスト", "入口", "参照実行"];
/// triage の一覧ごとの既定の行数。
pub const DEFAULT_TRIAGE_ROWS: usize = 8;
/// 一つの API ごとに引数を記録する既定の回数。
pub const DEFAULT_ARGS_LIMIT: u32 = 16;

/// 命令を実行するもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// 参照実行器。
    Reference,
    /// baseline の段だけの翻訳 (wasmi で動かす)。
    Baseline,
    /// 最適化の段へ上げる翻訳 (wasmi で動かす)。製品の既定と同じ段の選び方。
    Optimizing,
}

/// 実ホストの時計。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostClock {
    /// 実時間 (眠れば実時間で待つ)。
    Real,
    /// 仮想の時刻 (命令と眠りでだけ進む)。入力が無ければ同じファイルから毎回同じ実行になる (継続ベンチ)。
    Virtual,
}

/// ゲストへ届ける入力。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Device {
    /// 入力の機器が無い。
    Absent,
    /// ベンチの台本に答える。
    Bench,
    /// 時刻を決めた入力の台本 (`sake::trace::text::inputs` の読むテキスト)。
    Script(PathBuf),
    /// 体験版の場面の台本 (`sake_host_native::scenes::Scenes` の読むテキスト)。着いた画面と報告を `shots` に置く。
    Scenes {
        /// 台本。
        program: PathBuf,
        /// 着いた画面と報告を置くディレクトリ。
        shots: PathBuf,
    },
}

/// 計測の仕方 (run と replay に共通)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Measure {
    /// 記録を書く所。
    pub out: PathBuf,
    /// 命令を実行するもの。
    pub engine: Engine,
    /// ゲストの呼び出しの連なりの標本の間隔 (取らないなら `None`)。
    pub every: Option<NonZeroU64>,
    /// 引数と戻り値を記録する API の型 (`,` で区切る。無ければ記録しない)。
    pub args: Option<String>,
    /// 一つの API ごとに引数を記録する回数。
    pub args_limit: u32,
    /// 機械のフォント (Windows の Fonts) として添える .ttc・.ttf のディレクトリ (`--fonts`、無ければ添えない)。
    pub fonts: Option<PathBuf>,
}

/// コマンド。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// 計測して実行し、記録を書く。
    Run {
        /// 実行ファイル。
        exe: PathBuf,
        /// 計測の仕方。
        measure: Measure,
        /// C:\ にするディレクトリ。
        root: Option<PathBuf>,
        /// 命令の上限。
        steps: Option<u64>,
        /// ゲストの既定の ANSI コードページ。
        code_page: Option<CodePage>,
        /// ゲストから見える画面の大きさ。
        screen: Option<Screen>,
        /// ゲストへ届ける入力。
        device: Device,
        /// ホストとのやり取りを sake の記録 (sake-trace) へも書く。
        record: Option<PathBuf>,
        /// 実ホストの時計。
        clock: HostClock,
    },
    /// sake の記録 (sake-trace) を再生しながら計測する (同じ入力の前後を比べる)。
    Replay {
        /// 実行ファイル。
        exe: PathBuf,
        /// sake の記録。
        trace: PathBuf,
        /// 計測の仕方。
        measure: Measure,
        /// 記録した実行器と違う実行器で再生する (参照実行器の記録を翻訳した実行で再生して、実行器どうしを比べる)。
        cross: bool,
    },
    /// 一目で読む HTML のレポート。
    Report {
        /// 記録。
        profile: PathBuf,
        /// HTML を書く所。
        out: PathBuf,
        /// 題。
        title: Option<String>,
    },
    /// AI が読む JSON (止まった所・次に実装する API・遅い所)。
    Triage {
        /// 記録。
        profile: PathBuf,
        /// 一覧ごとの行数。
        rows: usize,
    },
    /// 体感の指標と全体の数 (`名前 値` の行。性能のゲートが読む)。
    Summary {
        /// 記録。
        profile: PathBuf,
    },
    /// VN Mirror Archive の体験版を取ってきて展開する。
    Fetch {
        /// 探す語 (作品名・ブランド名・ファイル名の一部、または SHA-256 の頭)。
        query: String,
        /// 当たるものを並べるだけで取らない。
        list: bool,
        /// manifest を取り直す。
        refresh: bool,
        /// 置き場 (無ければ既定)。
        cache: Option<PathBuf>,
    },
    /// 枠の名前ごとの表。
    Top {
        /// 記録。
        profile: PathBuf,
        /// 数える値。
        by: Weight,
        /// 枠の種類の印。
        kind: Option<String>,
        /// 行数。
        rows: usize,
    },
    /// 畳んだ連なり。
    Folded {
        /// 記録。
        profile: PathBuf,
        /// 数える値。
        by: Weight,
    },
    /// フレームグラフの HTML。
    Flame {
        /// 記録。
        profile: PathBuf,
        /// HTML を書く所。
        out: PathBuf,
        /// 題。
        title: Option<String>,
    },
    /// 二つの記録の比較。
    Diff {
        /// 旧の記録。
        base: PathBuf,
        /// 新の記録。
        new: PathBuf,
        /// 数える値。
        by: Weight,
        /// 行数。
        rows: usize,
    },
}

/// 選択肢を読んだもの。
#[derive(Debug, Default)]
struct Flags {
    fonts: Option<PathBuf>,
    out: Option<PathBuf>,
    engine: Option<Engine>,
    every: Option<u64>,
    no_guest: bool,
    root: Option<PathBuf>,
    steps: Option<u64>,
    by: Option<Weight>,
    kind: Option<String>,
    rows: Option<usize>,
    title: Option<String>,
    args: Option<String>,
    args_limit: Option<u32>,
    code_page: Option<CodePage>,
    screen: Option<Screen>,
    bench: bool,
    input: Option<PathBuf>,
    scenes: Option<PathBuf>,
    shots: Option<PathBuf>,
    record: Option<PathBuf>,
    virtual_clock: bool,
    list: bool,
    refresh: bool,
    cache: Option<PathBuf>,
    cross: bool,
}

impl Flags {
    /// 引数一つ `arg` を読む。値は `args` の次から取る。
    ///
    /// # 契約
    /// - 拒む: 知らないか値の無い選択肢、読めない値なら、その理由 @test(the_command_line_is_read_and_refused_with_reasons)
    /// - 後: 選択肢なら覚えて `None`、選択肢でなければその引数 @test(the_command_line_is_read_and_refused_with_reasons)
    /// - 変える: self, args
    /// - 失敗: 変えうる args — 読めない値を取った後で断る
    fn read(&mut self, arg: String, args: &mut impl Iterator<Item = String>) -> Result<Option<PathBuf>, String> {
        let mut value = |name: &str| args.next().ok_or(format!("{name} の値がありません"));
        match arg.as_str() {
            "-o" => self.out = Some(PathBuf::from(value("-o")?)),
            "--engine" => {
                let name = value("--engine")?;
                self.engine = Some(match name.as_str() {
                    "reference" => Engine::Reference,
                    "baseline" => Engine::Baseline,
                    "optimizing" => Engine::Optimizing,
                    _ => return Err(format!("--engine の値 {name}: reference・baseline・optimizing のどれか")),
                });
            }
            "--every" => {
                let text = value("--every")?;
                self.every = Some(text.parse::<u64>().ok().filter(|every| *every > 0).ok_or(format!("--every の値 {text}: 1 以上の整数"))?);
            }
            "--no-guest" => self.no_guest = true,
            "--root" => self.root = Some(PathBuf::from(value("--root")?)),
            "--steps" => {
                let text = value("--steps")?;
                self.steps = Some(text.parse::<u64>().map_err(|error| format!("--steps の値 {text}: {error}"))?);
            }
            "--by" => {
                let name = value("--by")?;
                self.by = Some(Weight::from_name(&name).ok_or(format!("--by の値 {name}: time・steps・bytes・allocs・calls のどれか"))?);
            }
            "--kind" => {
                let name = value("--kind")?;
                if !KINDS.contains(&name.as_str()) {
                    return Err(format!("--kind の値 {name}: {} のどれか", KINDS.join("・")));
                }
                self.kind = Some(name);
            }
            "-n" => {
                let text = value("-n")?;
                self.rows = Some(text.parse::<usize>().map_err(|error| format!("-n の値 {text}: {error}"))?);
            }
            "--title" => self.title = Some(value("--title")?),
            "--args" => self.args = Some(value("--args")?),
            "--args-limit" => {
                let text = value("--args-limit")?;
                self.args_limit = Some(text.parse::<u32>().ok().filter(|limit| *limit > 0).ok_or(format!("--args-limit の値 {text}: 1 以上の整数"))?);
            }
            "--codepage" => {
                let text = value("--codepage")?;
                self.code_page = Some(CodePage::from_name(&text).ok_or(format!("--codepage の値 {text}: 932 か 1252"))?);
            }
            "--screen" => {
                let text = value("--screen")?;
                self.screen = Some(Screen::from_name(&text).ok_or(format!("--screen の値 {text}: 1024x768 か 800x600 か 1280x720"))?);
            }
            "--fonts" => self.fonts = Some(PathBuf::from(value("--fonts")?)),
            "--bench" => self.bench = true,
            "--input" => self.input = Some(PathBuf::from(value("--input")?)),
            "--scenes" => self.scenes = Some(PathBuf::from(value("--scenes")?)),
            "--shots" => self.shots = Some(PathBuf::from(value("--shots")?)),
            "--record" => self.record = Some(PathBuf::from(value("--record")?)),
            "--virtual-clock" => self.virtual_clock = true,
            "--list" => self.list = true,
            "--refresh" => self.refresh = true,
            "--cross" => self.cross = true,
            "--cache" => self.cache = Some(PathBuf::from(value("--cache")?)),
            other if other.starts_with('-') => return Err(format!("知らない選択肢: {other}")),
            _ => return Ok(Some(PathBuf::from(arg))),
        }
        Ok(None)
    }
}

/// 引数を読む。
///
/// # Errors
///
/// コマンドが無い・知らない、値の無い選択肢、読めない値、そのコマンドで使えない選択肢、足りないか余分な引数。
///
/// # 契約
/// - 拒む: コマンドが無い・知らない、値の無い選択肢、読めない値、そのコマンドで使えない選択肢、一緒に使えない選択肢、足りないか余分な引数なら、その理由 @test(the_command_line_is_read_and_refused_with_reasons)
/// - 後: コマンドと、その引数と選択肢 (省いたものは既定) @test(the_command_line_is_read_and_refused_with_reasons)
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let command = args.next().ok_or("コマンドがありません")?;
    let mut flags = Flags::default();
    let mut positional = Vec::new();
    let mut used = Vec::new();
    while let Some(arg) = args.next() {
        if arg.starts_with('-') {
            used.push(arg.clone());
        }
        positional.extend(flags.read(arg, &mut args)?);
    }
    let allowed = allowed(&command)?;
    if let Some(flag) = used.iter().find(|flag| !allowed.contains(&flag.as_str())) {
        return Err(format!("{command} では {flag} を使えない"));
    }
    if flags.no_guest && flags.every.is_some() {
        return Err("--every と --no-guest は一緒に使えない".to_owned());
    }
    if flags.args_limit.is_some() && flags.args.is_none() {
        return Err("--args-limit は --args と一緒に使う".to_owned());
    }
    let device = match (flags.bench, flags.input, flags.scenes, flags.shots) {
        (false, None, None, None) => Device::Absent,
        (true, None, None, None) => Device::Bench,
        (false, Some(script), None, None) => Device::Script(script),
        (false, None, Some(program), Some(shots)) => Device::Scenes { program, shots },
        (false, None, Some(_), None) | (false, None, None, Some(_)) => return Err("--scenes と --shots は一緒に使う".to_owned()),
        _ => return Err("--bench と --input と --scenes は一緒に使えない".to_owned()),
    };
    let measure = Measure {
        out: flags.out.clone().unwrap_or_else(|| PathBuf::from(DEFAULT_PROFILE)),
        engine: flags.engine.unwrap_or(Engine::Optimizing),
        every: if flags.no_guest { None } else { NonZeroU64::new(flags.every.unwrap_or(DEFAULT_EVERY)) },
        args: flags.args,
        args_limit: flags.args_limit.unwrap_or(DEFAULT_ARGS_LIMIT),
        fonts: flags.fonts,
    };
    let mut positional = positional.into_iter();
    let mut next = |what: &str| positional.next().ok_or(format!("{what}がありません"));
    let (by, rows) = (flags.by.unwrap_or(Weight::Time), flags.rows.unwrap_or(DEFAULT_ROWS));
    let parsed = match command.as_str() {
        "run" => Command::Run { exe: next("実行ファイル")?, measure, root: flags.root, steps: flags.steps, code_page: flags.code_page, screen: flags.screen, device, record: flags.record, clock: if flags.virtual_clock { HostClock::Virtual } else { HostClock::Real } },
        "replay" => Command::Replay { exe: next("実行ファイル")?, trace: next("sake の記録")?, measure, cross: flags.cross },
        "top" => Command::Top { profile: next("記録")?, by, kind: flags.kind, rows },
        "folded" => Command::Folded { profile: next("記録")?, by },
        "flame" => {
            let profile = next("記録")?;
            let out = flags.out.unwrap_or_else(|| profile.with_extension("html"));
            Command::Flame { profile, out, title: flags.title }
        }
        "report" => {
            let profile = next("記録")?;
            let out = flags.out.unwrap_or_else(|| profile.with_extension("report.html"));
            Command::Report { profile, out, title: flags.title }
        }
        "summary" => Command::Summary { profile: next("記録")? },
        "triage" => Command::Triage { profile: next("記録")?, rows: flags.rows.unwrap_or(DEFAULT_TRIAGE_ROWS) },
        "fetch" => Command::Fetch { query: next("探す語")?.to_string_lossy().into_owned(), list: flags.list, refresh: flags.refresh, cache: flags.cache },
        _ => Command::Diff { base: next("旧の記録")?, new: next("新の記録")?, by, rows },
    };
    match positional.next() {
        Some(extra) => Err(format!("余分な引数: {}", extra.display())),
        None => Ok(parsed),
    }
}

/// コマンド `command` で使える選択肢。
///
/// # 契約
/// - 拒む: 知らないコマンドなら理由 @test(the_command_line_is_read_and_refused_with_reasons)
/// - 後: そのコマンドで使える選択肢の一覧 @test(the_command_line_is_read_and_refused_with_reasons)
fn allowed(command: &str) -> Result<&'static [&'static str], String> {
    Ok(match command {
        "run" => &["-o", "--engine", "--every", "--no-guest", "--args", "--args-limit", "--root", "--steps", "--codepage", "--screen", "--bench", "--input", "--scenes", "--shots", "--record", "--virtual-clock", "--fonts"],
        "replay" => &["-o", "--engine", "--every", "--no-guest", "--args", "--args-limit", "--cross", "--fonts"],
        "top" => &["--by", "--kind", "-n"],
        "folded" => &["--by"],
        "flame" | "report" => &["-o", "--title"],
        "summary" => &[],
        "triage" => &["-n"],
        "diff" => &["--by", "-n"],
        "fetch" => &["--list", "--refresh", "--cache"],
        other => return Err(format!("知らないコマンド: {other}")),
    })
}
