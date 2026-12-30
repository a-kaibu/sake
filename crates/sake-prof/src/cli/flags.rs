//! 命令の引数の読み方。

use super::*;

/// 選択肢を読んだもの。
#[derive(Debug, Default)]
pub(super) struct Flags {
    pub(super) fonts: Option<PathBuf>,
    pub(super) out: Option<PathBuf>,
    pub(super) engine: Option<Engine>,
    pub(super) every: Option<u64>,
    pub(super) no_guest: bool,
    pub(super) root: Option<PathBuf>,
    pub(super) steps: Option<u64>,
    pub(super) by: Option<Weight>,
    pub(super) kind: Option<String>,
    pub(super) rows: Option<usize>,
    pub(super) title: Option<String>,
    pub(super) args: Option<String>,
    pub(super) args_limit: Option<u32>,
    pub(super) code_page: Option<CodePage>,
    pub(super) screen: Option<Screen>,
    pub(super) bench: bool,
    pub(super) input: Option<PathBuf>,
    pub(super) scenes: Option<PathBuf>,
    pub(super) shots: Option<PathBuf>,
    pub(super) record: Option<PathBuf>,
    pub(super) virtual_clock: bool,
    pub(super) list: bool,
    pub(super) refresh: bool,
    pub(super) cache: Option<PathBuf>,
    pub(super) cross: bool,
}

impl Flags {
    /// 引数一つ `arg` を読む。値は `args` の次から取る。
    ///
    /// # 契約
    /// - 拒む: 知らないか値の無い選択肢、読めない値なら、その理由 @test(the_command_line_is_read_and_refused_with_reasons)
    /// - 後: 選択肢なら覚えて `None`、選択肢でなければその引数 @test(the_command_line_is_read_and_refused_with_reasons)
    /// - 失敗: 変えうる args — 読めない値を取った後で断る
    pub(super) fn read(&mut self, arg: String, args: &mut impl Iterator<Item = String>) -> Result<Option<PathBuf>, String> {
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
                self.screen = Some(text.parse::<Screen>().map_err(|unknown| format!("--screen の値 {unknown}"))?);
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
