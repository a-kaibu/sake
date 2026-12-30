//! ゲストと DLL を作り、置き場所を用意する。

use super::*;

/// 実機と比べるゲスト (一覧の順) と、結合するライブラリ。
pub(super) struct Workshop {
    pub(super) guests: Vec<Guest>,
    pub(super) libs: Libraries,
}

impl Workshop {
    pub(super) fn open() -> Result<Self, String> {
        let (sources, built) = (Path::new(SOURCES), Path::new(BUILT));
        tool::places(built, &[PLACE, FIRST_PLACE].map(Path::new))?;
        Ok(Self { guests: guests::read(sources)?.into_iter().filter(|guest| guest.golden).collect(), libs: guests::libraries(sources, built)? })
    }

    /// 互換パックを入れた後で動かすゲストか。
    pub(super) fn is_compat(&self, name: &str) -> bool {
        self.guests.iter().any(|guest| guest.name == name && guest.compat)
    }

    /// 引数の名前 (`ALL` は全て)。
    pub(super) fn chosen<'a>(&'a self, names: &[&'a str]) -> Result<Vec<&'a str>, String> {
        if names == ["ALL"] {
            return Ok(self.guests.iter().map(|guest| guest.name.as_str()).collect());
        }
        match names.iter().find(|name| !self.guests.iter().any(|guest| guest.name == **name)) {
            Some(unknown) => Err(format!("{SOURCES}/guests.toml に実機と比べるゲスト {unknown} が無い")),
            None => Ok(names.to_vec()),
        }
    }

    /// `chosen` を確かめるために動かすゲストを作って `dir` へ置く。動かす順に返す。
    pub(super) fn build(&self, dir: &Path, chosen: &[&str], before: Before) -> Result<Vec<&Guest>, String> {
        fs::create_dir_all(dir).map_err(at(dir))?;
        let (sources, built) = (Path::new(SOURCES), Path::new(BUILT));
        let names: Vec<&str> = self.guests.iter().map(|guest| guest.name.as_str()).collect();
        let wanted = needed(&names, chosen, before);
        let wanted: Vec<&Guest> = self.guests.iter().filter(|guest| wanted.contains(&guest.name.as_str())).collect();
        each(&wanted, |guest| guests::executable(sources, built, &self.libs, guest).map(drop))?;
        let mut candidates = Vec::new();
        for guest in &wanted {
            let exe = built.join(format!("{}.exe", guest.name));
            candidates.push(Candidate { name: &guest.name, desktop: uses_the_desktop(&fs::read(&exe).map_err(at(&exe))?) });
        }
        let run = native_run(&candidates, chosen, before);
        for (from, name) in BESIDE {
            put(from, name, dir, name)?;
        }
        let run: Vec<&Guest> = wanted.into_iter().filter(|guest| run.contains(&guest.name.as_str())).collect();
        for guest in &run {
            put(BUILT, &format!("{}.exe", guest.name), dir, &guest.file_name())?;
        }
        Ok(run)
    }
}

/// 終了コードを残すファイル。
pub(super) fn code_file(name: &str) -> PathBuf {
    Path::new(OUTPUTS).join(format!("windows-{name}.code"))
}
