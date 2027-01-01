//! 体験版の写しと書体の置き場。

use super::*;

/// 中身を確かめた、機械のフォントが過不足なく揃ったディレクトリ。体験版の実行はこれを受け取る。
pub(super) struct Fonts(pub(super) PathBuf);

impl Fonts {
    /// `folder` が `wanted` (名前と SHA-256) のフォントをちょうど持つか確かめる。sake は欠けたフォントがあっても止まらず、
    /// 別の字の寸法で先へ進むので、命令の数が黙って変わる。
    ///
    /// # 契約
    ///
    /// - 後: 返すのは `folder` の絶対の道筋 @test(only_the_exact_fonts_are_taken)
    /// - 拒む: 欠けたフォント、SHA-256 の違うフォント、`wanted` に無いフォントのファイル (.ttc .ttf .fon) @test(only_the_exact_fonts_are_taken)
    pub(super) fn checked(folder: &Path, wanted: &[(&str, [u8; 32])]) -> Result<Self, String> {
        let again = "(sake-ci fonts で置き直す)";
        for (name, sum) in wanted {
            let path = folder.join(name);
            let bytes = fs::read(&path).map_err(|error| format!("{} が読めない {again}: {error}", path.display()))?;
            if Sha256::digest(&bytes).as_slice() != sum {
                return Err(format!("{} の中身が決めた物と違う {again}", path.display()));
            }
        }
        for entry in fs::read_dir(folder).map_err(at(folder))? {
            let path = entry.map_err(at(folder))?.path();
            let font = path.extension().and_then(|kind| kind.to_str()).is_some_and(|kind| ["ttc", "ttf", "fon"].iter().any(|font| kind.eq_ignore_ascii_case(font)));
            if font && !wanted.iter().any(|(name, _)| path.file_name().is_some_and(|file| file == *name)) {
                return Err(format!("{} は決めたフォントでない", path.display()));
            }
        }
        absolute(folder).map(Self)
    }

    pub(super) fn machine() -> Result<Self, String> {
        Self::checked(Path::new(FOLDER), &MACHINE_FONTS.map(|(name, _, sum)| (name, sum)))
    }
}

/// 写しを作る所。
pub(super) struct Library {
    installs: BTreeMap<String, std::collections::BTreeSet<String>>,
}

impl Library {
    /// `trials` を置き場から取る。取った後に書かれたもの (体験版を直に動かしたゲームのセーブなど) があれば、実行が変わるので取り直す。
    pub(super) fn open(trials: &[&Trial]) -> Result<Self, String> {
        let games = Path::new(GAMES);
        fs::create_dir_all(games).map_err(at(games))?;
        let mut store = None;
        for trial in trials {
            let (dir, mark) = (games.join(&trial.sha), games.join(format!("{}.layer", trial.sha)));
            let Some(layer) = &trial.layer else {
                // まだ置き場に置いていない行は、手元で展開したものだけで動かす。
                if dir.is_dir() {
                    continue;
                }
                return Err(format!("{} の層がまだ無い (sake-trials store のダイジェストを {TRIALS} に書く)", trial.sha));
            };
            if !is_untouched(&dir, &mark, layer)? {
                if store.is_none() {
                    store = Some(Store::open("pull")?);
                }
                if let Some(store) = &store {
                    store.pull(layer, games, &dir)?;
                }
                write(&mark, layer)?;
            }
        }
        Ok(Self { installs: table::installs(&read(Path::new("docs/trial-installs.tsv"))?)? })
    }

    /// 体験版のまっさらな写しを作り、実行ファイルの絶対の道筋を返す。インストーラーで入れる体験版は、入れた後の置き方にする。
    pub(super) fn copy(&self, trial: &Trial, kind: &str) -> Result<PathBuf, String> {
        let work = Path::new(COPIES).join(format!("{}.{kind}", trial.sha));
        fresh(&work)?;
        output(Command::new("cp").arg("-a").arg(Path::new(GAMES).join(&trial.sha).join(".")).arg(&work))?;
        if let Some(kept) = self.installs.get(&trial.sha) {
            install(&work, kept)?;
        }
        absolute(work.join(&trial.exe))
    }

    pub(super) fn discard(trial: &Trial, kind: &str) -> Result<(), String> {
        remove(&Path::new(COPIES).join(format!("{}.{kind}", trial.sha)))
    }
}

/// 取った体験版 `dir` が、層 `layer` を取ったときのままか。
pub(super) fn is_untouched(dir: &Path, mark: &Path, layer: &str) -> Result<bool, String> {
    if !dir.is_dir() || !mark.is_file() || read(mark)? != layer {
        return Ok(false);
    }
    let changed = |path: &Path| fs::metadata(path).and_then(|data| data.modified()).map_err(at(path));
    let taken = changed(mark)?;
    for path in walk(dir)? {
        if changed(&path)? > taken {
            return Ok(false);
        }
    }
    Ok(true)
}

/// 写し `work` に `kept` のファイルだけを残し、空になったディレクトリも消す。無いファイルがあれば何も消さない。
pub fn install(work: &Path, kept: &std::collections::BTreeSet<String>) -> Result<(), String> {
    let kept: std::collections::BTreeSet<PathBuf> = kept.iter().map(|name| name.split('/').fold(work.to_owned(), |path, part| path.join(part))).collect();
    if let Some(missing) = kept.iter().find(|path| !path.is_file()) {
        return Err(format!("{} が無い", missing.display()));
    }
    for path in walk(work)? {
        if !path.is_dir() {
            if !kept.contains(&path) {
                fs::remove_file(&path).map_err(at(&path))?;
            }
        } else if path != work && fs::read_dir(&path).map_err(at(&path))?.next().is_none() {
            fs::remove_dir(&path).map_err(at(&path))?;
        }
    }
    Ok(())
}
