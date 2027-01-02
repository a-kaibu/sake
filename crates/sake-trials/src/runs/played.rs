//! 体験版を Node (V8) で動かす `node/prof.mjs` の指定。翻訳したコードは配る物と同じく V8 が動かす。

use std::ffi::OsString;
use std::path::Path;

use sake_trials::table::Trial;

/// 翻訳の実行器。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Engine {
    /// baseline の段だけの翻訳。
    Baseline,
    /// 最適化の段へ上げる翻訳 (製品の既定)。
    Optimizing,
}

impl Engine {
    /// 参照実行器の記録と比べる実行器。
    pub(super) const TRANSLATED: [Engine; 2] = [Engine::Baseline, Engine::Optimizing];

    /// 記録やログの名前に使う呼び名。
    pub(super) const fn name(self) -> &'static str {
        match self {
            Engine::Baseline => "baseline",
            Engine::Optimizing => "optimizing",
        }
    }

    /// この実行器を選ぶ指定。
    const fn flags(self) -> &'static [&'static str] {
        match self {
            Engine::Baseline => &["--baseline"],
            Engine::Optimizing => &[],
        }
    }
}

/// どう動かすか。
#[derive(Clone, Copy, Debug)]
pub(super) enum Run<'a> {
    /// 継続ベンチ: 命令の上限まで製品の既定の翻訳で動かし、100 万命令ごとの標本を取る。
    Measured,
    /// 頭の `steps` 命令を参照実行器で動かし、ホストとのやり取りを `trace` に記録する。
    Recorded { steps: u64, trace: &'a Path },
    /// 参照実行器の記録 `trace` を翻訳の実行器 `engine` で再生する。記録と違えば失敗する。
    Replayed { engine: Engine, trace: &'a Path },
}

/// `node/prof.mjs` の、記録 `profile` より後の指定。仮想の時計で動かし、体験版へ届ける入力の台本 `input` があれば渡す
/// (再生は記録の設定と入力で動く)。
pub(super) fn words(trial: &Trial, run: Run<'_>, input: Option<&Path>) -> Vec<OsString> {
    let clocked = |steps: u64| {
        let mut words: Vec<OsString> = ["--virtual-clock", "--codepage", &trial.codepage, "--screen", &trial.screen, "--steps", &steps.to_string()].map(OsString::from).to_vec();
        if let Some(input) = input {
            words.extend(["--input".into(), input.into()]);
        }
        words
    };
    match run {
        Run::Measured => {
            let mut words = clocked(trial.steps.get());
            words.extend(["--every", "1000000"].map(OsString::from));
            words
        }
        Run::Recorded { steps, trace } => {
            let mut words = clocked(steps);
            words.extend(["--reference", "--no-guest", "--record"].map(OsString::from));
            words.push(trace.into());
            words
        }
        Run::Replayed { engine, trace } => {
            let mut words: Vec<OsString> = ["--no-guest", "--cross", "--replay"].map(OsString::from).to_vec();
            words.push(trace.into());
            words.extend(engine.flags().iter().map(OsString::from));
            words
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use sake_trials::table;

    use super::{Engine, Run, words};

    #[test]
    fn each_run_passes_the_trial_settings_to_the_node_profiler() {
        let row = "aa\t932\t600\tNScripter\t2005\ta.exe\t-\t200\t1280x720\tabout\n";
        let trials = table::trials(row).unwrap();
        let trial = trials.first().unwrap();
        let shown = |run, input| words(trial, run, input).join(std::ffi::OsStr::new(" ")).into_string().unwrap();
        let clocked = "--virtual-clock --codepage 932 --screen 1280x720 --steps";
        assert_eq!(shown(Run::Measured, None), format!("{clocked} 600 --every 1000000"));
        assert_eq!(shown(Run::Recorded { steps: 150, trace: Path::new("t") }, Some(Path::new("i"))), format!("{clocked} 150 --input i --reference --no-guest --record t"));
        let replays: Vec<String> = Engine::TRANSLATED.into_iter().map(|engine| shown(Run::Replayed { engine, trace: Path::new("t") }, Some(Path::new("i")))).collect();
        assert_eq!(replays, ["--no-guest --cross --replay t --baseline", "--no-guest --cross --replay t"]);
        assert_eq!(Engine::TRANSLATED.map(Engine::name), ["baseline", "optimizing"]);
    }
}
