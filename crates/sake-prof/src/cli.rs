//! コマンドの引数。
//!
//! ```text
//! sake-prof run <実行ファイル> [-o <記録>] [--engine <reference|baseline|optimizing>] [--every <命令の数>|--no-guest] [--root <ディレクトリ>] [--steps <上限>]
//! sake-prof top <記録> [--by <time|steps|bytes|allocs|calls>] [--kind <段|API|kome|ゲスト|入口>] [-n <行>]
//! sake-prof folded <記録> [--by …]
//! sake-prof flame <記録> [-o <HTML>] [--title <題>]
//! sake-prof diff <旧の記録> <新の記録> [--by …] [-n <行>]
//! ```

use core::num::NonZeroU64;
use std::path::PathBuf;

use crate::report::Weight;

/// 使い方。
pub const HELP: &str = "使い方:
  sake-prof run <実行ファイル> [-o <記録>] [--engine <reference|baseline|optimizing>] [--every <命令の数>|--no-guest] [--root <ディレクトリ>] [--steps <上限>]
  sake-prof top <記録> [--by <time|steps|bytes|allocs|calls>] [--kind <段|API|kome|ゲスト|入口>] [-n <行>]
  sake-prof folded <記録> [--by <…>]
  sake-prof flame <記録> [-o <HTML>] [--title <題>]
  sake-prof diff <旧の記録> <新の記録> [--by <…>] [-n <行>]";

/// 標本の既定の間隔 (命令の数)。
pub const DEFAULT_EVERY: u64 = 10_000;
/// 表の既定の行数。
pub const DEFAULT_ROWS: usize = 30;
/// 記録の既定の名前。
pub const DEFAULT_PROFILE: &str = "sake.sakeprof";
/// 枠の種類の印。
pub const KINDS: [&str; 5] = ["段", "API", "kome", "ゲスト", "入口"];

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

/// コマンド。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// 計測して実行し、記録を書く。
    Run {
        /// 実行ファイル。
        exe: PathBuf,
        /// 記録を書く所。
        out: PathBuf,
        /// 命令を実行するもの。
        engine: Engine,
        /// ゲストの呼び出しの連なりの標本の間隔 (取らないなら `None`)。
        every: Option<NonZeroU64>,
        /// C:\ にするディレクトリ。
        root: Option<PathBuf>,
        /// 命令の上限。
        steps: Option<u64>,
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
}

/// 引数を読む。
///
/// # Errors
///
/// コマンドが無い・知らない、値の無い選択肢、読めない値、そのコマンドで使えない選択肢、足りないか余分な引数。
///
/// # 契約
/// - 前: なし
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
        let mut value = |name: &str| args.next().ok_or(format!("{name} の値がありません"));
        match arg.as_str() {
            "-o" => flags.out = Some(PathBuf::from(value("-o")?)),
            "--engine" => {
                let name = value("--engine")?;
                flags.engine = Some(match name.as_str() {
                    "reference" => Engine::Reference,
                    "baseline" => Engine::Baseline,
                    "optimizing" => Engine::Optimizing,
                    _ => return Err(format!("--engine の値 {name}: reference・baseline・optimizing のどれか")),
                });
            }
            "--every" => {
                let text = value("--every")?;
                flags.every = Some(text.parse::<u64>().ok().filter(|every| *every > 0).ok_or(format!("--every の値 {text}: 1 以上の整数"))?);
            }
            "--no-guest" => flags.no_guest = true,
            "--root" => flags.root = Some(PathBuf::from(value("--root")?)),
            "--steps" => {
                let text = value("--steps")?;
                flags.steps = Some(text.parse::<u64>().map_err(|error| format!("--steps の値 {text}: {error}"))?);
            }
            "--by" => {
                let name = value("--by")?;
                flags.by = Some(Weight::from_name(&name).ok_or(format!("--by の値 {name}: time・steps・bytes・allocs・calls のどれか"))?);
            }
            "--kind" => {
                let name = value("--kind")?;
                if !KINDS.contains(&name.as_str()) {
                    return Err(format!("--kind の値 {name}: {} のどれか", KINDS.join("・")));
                }
                flags.kind = Some(name);
            }
            "-n" => {
                let text = value("-n")?;
                flags.rows = Some(text.parse::<usize>().map_err(|error| format!("-n の値 {text}: {error}"))?);
            }
            "--title" => flags.title = Some(value("--title")?),
            other if other.starts_with('-') => return Err(format!("知らない選択肢: {other}")),
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    let allowed: &[&str] = match command.as_str() {
        "run" => &["-o", "--engine", "--every", "--no-guest", "--root", "--steps"],
        "top" => &["--by", "--kind", "-n"],
        "folded" => &["--by"],
        "flame" => &["-o", "--title"],
        "diff" => &["--by", "-n"],
        other => return Err(format!("知らないコマンド: {other}")),
    };
    if let Some(flag) = used.iter().find(|flag| !allowed.contains(&flag.as_str())) {
        return Err(format!("{command} では {flag} を使えない"));
    }
    if flags.no_guest && flags.every.is_some() {
        return Err("--every と --no-guest は一緒に使えない".to_owned());
    }
    let mut positional = positional.into_iter();
    let mut next = |what: &str| positional.next().ok_or(format!("{what}がありません"));
    let by = flags.by.unwrap_or(Weight::Time);
    let rows = flags.rows.unwrap_or(DEFAULT_ROWS);
    let parsed = match command.as_str() {
        "run" => Command::Run {
            exe: next("実行ファイル")?,
            out: flags.out.unwrap_or_else(|| PathBuf::from(DEFAULT_PROFILE)),
            engine: flags.engine.unwrap_or(Engine::Optimizing),
            every: if flags.no_guest { None } else { NonZeroU64::new(flags.every.unwrap_or(DEFAULT_EVERY)) },
            root: flags.root,
            steps: flags.steps,
        },
        "top" => Command::Top { profile: next("記録")?, by, kind: flags.kind, rows },
        "folded" => Command::Folded { profile: next("記録")?, by },
        "flame" => {
            let profile = next("記録")?;
            let out = flags.out.unwrap_or_else(|| profile.with_extension("html"));
            Command::Flame { profile, out, title: flags.title }
        }
        _ => Command::Diff { base: next("旧の記録")?, new: next("新の記録")?, by, rows },
    };
    match positional.next() {
        Some(extra) => Err(format!("余分な引数: {}", extra.display())),
        None => Ok(parsed),
    }
}
