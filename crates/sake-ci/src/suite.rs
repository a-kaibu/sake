//! 変更に関わる試験の選び方と、選んだ試験を走らせる nextest の引数。
//!
//! 全ての試験は毎朝 main で走る。PR と main の毎時の run は、変えた所に関わる試験だけを走らせる。
//!
//! - 変えた行を囲む関数を挙げ、[`Map`] でその関数を通る試験を選ぶ。関数の外を消したか書き換えたら、そのファイルの関数を通る試験、それも無ければ
//!   (定数の表など) 同じディレクトリの関数を通る試験を選ぶ。
//! - 一つの変更に関わる試験が多ければ標本にする ([`sample`])。
//! - 変えたファイルに書いた試験のうち、足したものと表にまだ無いものは、いつも走らせる。
//! - 保存する型 (`Save`) のあるファイルを変えたら、前のビルドの保存を開く試験と、型を台帳と比べる試験 ([`SAVES`]) を、標本にせずいつも走らせる。
//!   型のある所で前の版の保存を読む試験 (名前の終わりが [`OPENS`]) も、同じく全て走らせる。
//! - ソースでないファイル (`include_str!` する表) を変えたら、読み込むソースに書いた試験を、標本にせず全て走らせる。
//! - 試験の土台の crate ([`SUPPORT`]: 偽のホストなど) を変えたら、変えたファイルを通る試験を、標本にせず全て走らせる。
//! - 関数の表の行のあるソース (`row!`・`api!`) を変えたら、表の全体を調べる試験 ([`TABLES`]) を全て走らせる。
//! - 台帳 ([`LEDGER`]) を変えたら、変える前の台帳の保存を読めることを、ここで確かめる ([`kept`])。
//! - 表が無いか、Rust の版を変えたら、全てを走らせる。

use std::collections::{BTreeMap, BTreeSet};

use crate::change::{Change, File};
use crate::code::{self, Touched, enclosing, functions, idle, in_name};
use crate::guests;
use crate::map::{Map, Test};
use crate::pick::{Choice, sample};
use crate::repo::{PENDING, Repo, Targets, ends, resolved};
use sake_save::shape::Ledger;

/// 表に無い試験の指し方。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// この名前の関数 (どのモジュールのものでも)。
    Function(String),
    /// このモジュールの全て。
    Module(String),
    /// 実行ファイルの全て。
    Whole,
}

/// 走らせる試験。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Picked {
    /// 表にある試験。
    pub known: BTreeSet<Test>,
    /// 表に無い試験: 実行ファイル ([`Test::binary`] と同じ名前) とその中の部分。
    pub fresh: BTreeSet<(String, Part)>,
}

impl Picked {
    /// 選んだものの数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.known.len().saturating_add(self.fresh.len())
    }

    /// 走らせるものが無いか。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// リンターの試験は、リンターのジョブがいつも全て走らせる。
const LINT: &str = "sake-lint";
/// Node で Wasm を動かす試験の crate。通る関数を計測できないので、Node のホストを変えたときと毎朝だけ走らせる。
pub const NODE: &str = "sake-node";
/// ゲストの一覧から作る試験の実行ファイル。
const GUESTS: &str = "sake::guests";
/// 前のビルドの保存を今のビルドで開く試験と、保存する型を台帳と比べる試験 (実行ファイルと関数)。
const SAVES: (&str, [&str; 3]) = ("sake::saves", ["saves_of_earlier_builds_go_on_in_this_build", "every_saved_type_keeps_its_numbers", "saves_have_the_shape_of_the_ledger"]);
/// 関数の表の全体を Windows の記録や互いと突き合わせる試験。表に行を足しても試験の通る関数は変わらないので、通った関数からは選べない
/// (user32 に export に無い行を足した PR 656 は、これを走らせずに main を壊した)。
const TABLES: [&str; 3] = ["sake::exports", "sake::ordinals", "sake-windows::shelf"];
/// 前の版の保存の見本を、型のあるモジュールで読む試験の名前の終わり。
const OPENS: &str = "_still_opens";
/// 試験の土台の crate: 製品でなく、試験の見るものを作る。ここの変更はどの試験の結果も直に変えうるので、標本にしない
/// (偽のホストを変えた PR 766 は、書き込みのコピーを数える試験を標本から落として main を壊した)。
const SUPPORT: [&str; 7] = ["sake-dst", "sake-dst-unix", "sake-dst-windows", "sake-harness", "sake-host-fake", "sake-runner", "sake-testkit"];
/// ゲストを試験の既定のホストで動かす試験の名前の終わり。
const DEFAULT_HOST: &str = "::the_default_host_matches_windows";
/// 変えた関数を通るゲストを、標本にせず全て走らせる数の上限。ゲストは作り終えた実行ファイルで動き、361 本で 1 分 (4 コア)。窓の作成のように
/// 多くのゲストが通る関数は、壊れ方がゲストごとに違い、標本では落とす (PR 1667 は rich20 と ctltwo を壊したまま緑で、8 本の標本はどちらも
/// 含まなかった)。
const SWEPT: usize = 500;
/// 保存する型の番号の台帳。
const LEDGER: &str = "crates/sake/tests/data/saves/ledger.txt";
/// 全ての試験の作り方と走らせ方。
const SETTINGS: [&str; 4] = ["Cargo.toml", "Cargo.lock", ".config/nextest.toml", "crates/sake-ci/src/run.rs"];

/// 保存する型か、台帳か、保存の形式を変えうる変更か。型の欄を変える行に番号の印があるとは限らないので、印のあるファイルの変更を全て数える。
fn saved(file: &File, package: &str) -> bool {
    file.path == LEDGER || package.starts_with("sake-save") || [&file.old, &file.new].into_iter().flatten().any(|text| text.contains("#[save(") || text.contains("Save for "))
}

/// 変えた後の台帳の型が、変える前の台帳の保存を全て読めること。台帳は今の型に合わせて書き直せるので、試験だけでは、番号を変えて台帳も書き直した変更を見つけられない。
fn kept(change: &Change) -> Result<(), String> {
    let Some(File { old: Some(old), new, .. }) = change.file(LEDGER) else { return Ok(()) };
    let read = |text: &str| text.parse::<Ledger>().map_err(|error| format!("{LEDGER}: {error}"));
    let broken = read(new.as_deref().unwrap_or_default())?.cannot_read(&read(old)?);
    if broken.is_empty() { Ok(()) } else { Err(format!("{LEDGER}: 前の保存を開けなくなる:\n{}", broken.join("\n"))) }
}

/// 下げた上限が、その crate を変えた PR のものであること。変えていない crate の上限を今の数に詰めると、同じ時にその余りを使った PR と重なって、
/// どちらも緑のまま main が上限を超える (crate に触れない PR 1380 が user32 の計算の上限を詰めて main を赤くした)。数え方 (sake-lint) を
/// 変える変更は、どの crate の数も変えうる。
///
/// PR だけで確かめる (`scope`)。main に入った後で落としても、その run の検査が全部飛ぶだけになる。
///
/// # Errors
///
/// 中身を変えていない crate の上限を下げたか、architecture.toml を読めない。
pub fn tightened(change: &Change) -> Result<(), String> {
    const CEILINGS: [&str; 5] = ["unexplained", "swappable", "calculations", "unproven", "trusted"];
    let Some(File { old: Some(old), new: Some(new), .. }) = change.file("architecture.toml") else { return Ok(()) };
    if change.touches(&["crates/sake-lint/"]) {
        return Ok(());
    }
    let read = |text: &str| text.parse::<toml::Table>().map_err(|error| format!("architecture.toml: {error}"));
    let (old, new) = (read(old)?, read(new)?);
    let components = |table: &toml::Table| table.get("component").and_then(toml::Value::as_table).cloned().unwrap_or_default();
    let now = components(&new);
    for (name, before) in components(&old) {
        let Some(after) = now.get(&name).filter(|_| !change.touches(&[&format!("crates/{name}/")])) else { continue };
        for key in CEILINGS {
            let most = |component: &toml::Value| component.get(key).and_then(toml::Value::as_integer).unwrap_or(0);
            let (from, to) = (most(&before), most(after));
            if to < from {
                return Err(format!("architecture.toml: {name} の中身を変えていないのに {key} を {from} から {to} へ下げた。他の PR の分は詰めずに戻す"));
            }
        }
    }
    Ok(())
}

/// この PR が、何も言わない契約の行 (sake_lint::strip が消す行) を足していないこと。`docs/filler-pending.txt` の crate はまだ消していないので
/// 見ない。変える前から残っていたファイルも見ない: 古い main で緑になった PR の持ち込んだ行で、関係のない PR を落とさない。
///
/// # Errors
///
/// 変えたファイルに、この PR の足した決まり文句がある。
pub fn filler(change: &Change, repo: &Repo) -> Result<(), String> {
    let pending = repo.text(PENDING);
    let added: Vec<&str> = change
        .files
        .iter()
        .filter(|file| {
            let Some((name, _)) = file.path.strip_prefix("crates/").and_then(|path| path.split_once('/')) else { return false };
            let clean = |text: &str| sake_lint::strip(text).is_none();
            ends(&file.path, &["rs"]) && !pending.lines().any(|line| line == name) && file.old.as_deref().is_none_or(clean) && !file.new.as_deref().is_none_or(clean)
        })
        .map(|file| file.path.as_str())
        .collect();
    if added.is_empty() { Ok(()) } else { Err(format!("何も言わない契約の行を足している (docs/contracts.md)。`cargo run -q -p sake-lint -- strip {}` で消す", added.join(" "))) }
}

/// 結合試験のソース `path` の、crate と、その後の道。
fn beside(path: &str) -> Option<(&str, &str)> {
    path.strip_prefix("crates/")?.split_once("/tests/")
}

/// 結合試験のソース `path` を使う実行ファイル。common/ の下と、名前の付いた試験のディレクトリの外のものは、それを読み込む全ての実行ファイル。
fn binaries(repo: &Repo, path: &str) -> BTreeSet<String> {
    let Some((package, inside)) = beside(path) else { return BTreeSet::new() };
    let first = inside.split('/').next().unwrap_or(inside);
    if first != "common" {
        return BTreeSet::from([format!("{package}::{}", first.strip_suffix(".rs").unwrap_or(first))]);
    }
    let stem = path.rsplit('/').next().and_then(|name| name.split('.').next()).unwrap_or(path);
    let uses = [format!("common/{stem}"), "mod common".to_owned(), format!("mod {stem};")];
    let folder = format!("crates/{package}/tests/");
    repo.under(&folder, ".rs").filter(|(path, text)| !path.contains("/common/") && uses.iter().any(|word| text.contains(word.as_str()))).flat_map(|(path, _)| binaries(repo, path)).collect()
}

/// 試験の印 (`#[test]`) のある関数か。
fn is_test(function: &code::Function<'_>) -> bool {
    function.marks.contains(&"#[test]")
}

/// 試験を選ぶ間の、表と、選んだもの。
struct Selection<'a> {
    map: &'a Map,
    repo: &'a Repo,
    chosen: Picked,
    groups: Vec<BTreeSet<Test>>,
}

impl Selection<'_> {
    /// 実行ファイル `binary` の、`wanted` に合う試験。
    fn of(&self, binary: &str, wanted: impl Fn(&Test) -> bool) -> BTreeSet<Test> {
        self.map.tests().filter(|test| test.binary == binary && wanted(test)).cloned().collect()
    }

    /// 変えたファイル `file` に書いた試験を選ぶ: 変えたものと、表に無いもの。`binaries` は、そのファイルを使いうる実行ファイル。
    fn written(&mut self, file: &File, binaries: &BTreeSet<String>, touched: &Touched) {
        for function in functions(file.new.as_deref().unwrap_or("")).into_iter().filter(is_test) {
            let known: BTreeSet<Test> = binaries.iter().flat_map(|binary| self.of(binary, |test| test.function() == function.name)).collect();
            if known.is_empty() {
                self.chosen.fresh.extend(binaries.iter().map(|binary| (binary.clone(), Part::Function(function.name.to_owned()))));
            } else if touched.functions.contains(function.name) {
                self.chosen.known.extend(known);
            }
        }
    }

    /// 前の版の保存を読む試験を、書いてある crate の全てから選ぶ。見本は型と別の場所にあるので、型を変えたファイルからは辿れない。
    fn openers(&mut self) {
        for (path, text) in self.repo.under("crates/", ".rs").filter(|(_, text)| text.contains(OPENS)) {
            let Some((package, _)) = code::module(path) else { continue };
            let found = functions(text).into_iter().filter(|function| is_test(function) && function.name.ends_with(OPENS));
            self.chosen.fresh.extend(found.map(|function| (package.to_owned(), Part::Function(function.name.to_owned()))));
        }
    }

    /// ソースでないファイル `data` を読み込むソース (とその下のモジュール) に書いた試験を全て選ぶ。表の行を調べる試験は、表を読む関数を通るだけなので、
    /// 通った関数からの標本では落ちる。
    fn readers(&mut self, data: &str) {
        let name = data.rsplit('/').next().unwrap_or(data);
        let reads = |path: &str, text: &str| {
            let included = text.split("include_str!(\"").skip(1).chain(text.split("include_bytes!(\"").skip(1));
            included.filter_map(|rest| rest.split_once('"')).any(|(to, _)| resolved(path, to) == data)
        };
        let owners: Vec<&str> = self.repo.under("crates/", ".rs").filter(|(path, text)| text.contains(name) && reads(path, text)).map(|(path, _)| path).collect();
        for owner in owners {
            // 結合試験のソースが読むもの (tests/ から src の表を `include_str!` する試験) は、その実行ファイルの試験を選ぶ。
            if beside(owner).is_some() {
                let names: Vec<String> = self.repo.under("crates/", ".rs").filter(|(path, _)| *path == owner).flat_map(|(_, text)| functions(text).into_iter().filter(is_test).map(|function| function.name.to_owned()).collect::<Vec<_>>()).collect();
                for binary in binaries(self.repo, owner) {
                    if names.is_empty() {
                        self.chosen.fresh.insert((binary, Part::Whole));
                    } else {
                        self.chosen.fresh.extend(names.iter().map(|name| (binary.clone(), Part::Function(name.clone()))));
                    }
                }
                continue;
            }
            let below = format!("{}/", owner.strip_suffix(".rs").unwrap_or(owner));
            for (path, text) in self.repo.under("crates/", ".rs").filter(|(path, _)| *path == owner || path.starts_with(&below)) {
                let Some((package, _)) = code::module(path) else { continue };
                let tests = functions(text).into_iter().filter(is_test);
                self.chosen.fresh.extend(tests.map(|function| (package.to_owned(), Part::Function(function.name.to_owned()))));
            }
        }
    }

    /// 製品のソース。
    fn source(&mut self, file: &File, package: &str) -> Result<(), String> {
        let touched = if ends(&file.path, &["rs"]) { code::touched(file) } else { Touched { outside: true, ..Touched::default() } };
        self.groups.extend(touched.functions.iter().map(|name| self.map.through(&file.path, name)));
        if touched.outside {
            let own = self.map.through_file(&file.path);
            let folder = file.path.rfind('/').map_or("", |at| &file.path[..=at]);
            self.groups.push(if own.is_empty() { self.map.through_folder(folder) } else { own });
        }
        let Targets { library, programs, .. } = self.repo.targets(package)?;
        let units = library.then(|| package.to_owned()).into_iter().chain(programs.iter().map(|name| format!("{package}::bin/{name}"))).collect();
        self.written(file, &units, &touched);
        Ok(())
    }

    /// 結合試験のソースとデータ。
    fn integration(&mut self, file: &File) {
        let touched = if ends(&file.path, &["rs"]) { code::touched(file) } else { Touched { outside: true, ..Touched::default() } };
        let users = binaries(self.repo, &file.path);
        self.written(file, &users, &touched);
        for binary in users {
            let all = self.of(&binary, |_| true);
            if all.is_empty() {
                self.chosen.fresh.insert((binary, Part::Whole));
                continue;
            }
            // 試験でない関数 (補助) を変えたら、その実行ファイルの全てに関わる。
            let helper = touched.functions.iter().any(|name| !all.iter().any(|test| test.function() == name));
            if touched.outside || helper {
                self.groups.push(all);
            }
        }
    }

    /// 試験のソースの行のうち、`words` が答える語のあるもの: (語, 実行ファイル, その行を囲む関数)。
    fn mentions(&self, words: impl Fn(&str) -> Vec<String>) -> BTreeSet<(String, String, Option<String>)> {
        let mut found = BTreeSet::new();
        for (path, text) in self.repo.under("crates/", ".rs").filter(|(path, _)| beside(path).is_some_and(|(package, _)| package != LINT)) {
            let hits: Vec<(usize, String)> = (1..).zip(text.lines()).filter(|(_, line)| !idle(line)).flat_map(|(at, line)| words(line).into_iter().map(move |word| (at, word))).collect();
            if hits.is_empty() {
                continue;
            }
            let inside = functions(text);
            for binary in binaries(self.repo, path) {
                found.extend(hits.iter().map(|(line, word)| (word.clone(), binary.clone(), enclosing(&inside, *line).map(|function| function.name.to_owned()))));
            }
        }
        found
    }

    /// 書いた所 (`binary` の関数 `function` か、関数の外) の試験。試験でない所なら、実行ファイルの全てで、偽を添える。
    fn there(&self, binary: &str, function: Option<&str>) -> (BTreeSet<Test>, bool) {
        let named = self.of(binary, |test| function == Some(test.function()));
        if named.is_empty() { (self.of(binary, |_| true), false) } else { (named, true) }
    }

    /// ゲスト -> それを動かす試験。
    fn guests(&self, names: &BTreeSet<String>) -> BTreeMap<String, BTreeSet<Test>> {
        let mut found: BTreeMap<String, BTreeSet<Test>> = names.iter().map(|name| (name.clone(), BTreeSet::new())).collect();
        if names.is_empty() {
            return found;
        }
        for (name, tests) in &mut found {
            let word = format!("_{name}_");
            let named = |test: &&Test| test.binary.split_once("::").is_some_and(|(_, file)| file == name) || test.name.split("::").any(|part| format!("_{part}_").contains(&word));
            tests.extend(self.map.tests().filter(named).cloned());
        }
        let by_name = found.clone();
        for (name, binary, function) in self.mentions(|line| guest_words(line, names)) {
            let (tests, exact) = self.there(&binary, function.as_deref());
            // 名前にゲストの名前の付いた試験がある実行ファイルでは、試験でない所 (一覧の定数など) に書いた名前から全てには広げない。
            // ゲストの一覧から作る実行ファイル ([`GUESTS`]) は、試験の名前がゲストの名前を持つ。名前で引けないゲストは足したもので、
            // その試験は [`select`] が名前で走らせる。一覧に名前を書いた行から全てには広げない (PR 1602 は 3276 件を走らせた)。
            let unnamed = binary != GUESTS && !by_name.get(&name).is_some_and(|tests| tests.iter().any(|test| test.binary == binary));
            if (exact || unnamed) && let Some(all) = found.get_mut(&name) {
                all.extend(tests);
            }
        }
        found
    }
}

/// 行 `line` に、文字列 (`"menu"`) か定数 (`MENU`・`MENU_GOLDEN`) で書いた、`names` のゲスト。
fn guest_words(line: &str, names: &BTreeSet<String>) -> Vec<String> {
    let mut found = Vec::new();
    let mut before = "";
    for word in line.split_inclusive(|c: char| !in_name(c)) {
        let (name, end) = word.char_indices().next_back().filter(|(_, c)| !in_name(*c)).map_or((word, ""), |(at, _)| word.split_at(at));
        if before == "\"" && end == "\"" && names.contains(name) {
            found.push(name.to_owned());
        } else if !name.is_empty() && !name.contains(|c: char| c.is_ascii_lowercase()) {
            let lower = name.to_ascii_lowercase();
            let short = lower.rsplit_once('_').map(|(guest, _)| guest.to_owned());
            found.extend([Some(lower), short].into_iter().flatten().find(|name| names.contains(name)));
        }
        before = end;
    }
    found
}

/// 試験の土台のソース `file` の変更に関わる試験の全て。変えた行が表にある関数の中だけか、宣言を足しただけなら、その関数を通る試験。表に無い
/// 関数 (新しい trait の実装は呼び手を変えずに効く) か、関数の外の行を変えたら、ファイルを通る試験 (無ければ crate の全て)。
fn supported(map: &Map, file: &File, package: &str) -> BTreeSet<Test> {
    let touched = if ends(&file.path, &["rs"]) { code::touched(file) } else { Touched { outside: true, ..Touched::default() } };
    let through: Vec<BTreeSet<Test>> = touched.functions.iter().map(|name| map.through(&file.path, name)).collect();
    if !touched.outside && through.iter().all(|tests| !tests.is_empty()) {
        return through.into_iter().flatten().collect();
    }
    let own = map.through_file(&file.path);
    if own.is_empty() { map.through_folder(&format!("crates/{package}/")) } else { own }
}

/// `groups` の組を小さい順に見て、合わせて [`SWEPT`] 本に収まる組の、既定のホストのゲストの全て。
fn swept(groups: &[BTreeSet<Test>]) -> BTreeSet<Test> {
    let mut hosted: Vec<BTreeSet<&Test>> = groups.iter().map(|group| group.iter().filter(|test| test.binary == GUESTS && test.name.ends_with(DEFAULT_HOST)).collect()).collect();
    hosted.sort_by_key(BTreeSet::len);
    let mut found: BTreeSet<&Test> = BTreeSet::new();
    for group in hosted {
        if found.union(&group).count() <= SWEPT {
            found.extend(group);
        }
    }
    found.into_iter().cloned().collect()
}

/// 変更 `change` で走らせる試験。`map` が無ければ全て。
///
/// # Errors
///
/// ゲストの一覧か Cargo.toml を読めないか、変えた台帳が前の保存を読めない ([`kept`])。
pub fn select(change: &Change, map: Option<&Map>, repo: &Repo) -> Result<Choice<Picked>, String> {
    kept(change)?;
    let Some(map) = map.filter(|_| change.file("rust-toolchain.toml").is_none()) else { return Ok(Choice::All) };
    let mut selection = Selection { map, repo, chosen: Picked::default(), groups: Vec::new() };
    for file in &change.files {
        let Some((package, inside)) = file.path.strip_prefix("crates/").and_then(|path| path.split_once('/')).filter(|(package, _)| *package != LINT) else { continue };
        if saved(file, package) {
            selection.chosen.fresh.extend(SAVES.1.map(|test| (SAVES.0.to_owned(), Part::Function(test.to_owned()))));
        }
        if inside.starts_with("src/") && [&file.old, &file.new].into_iter().flatten().any(|text| ["row!(", "api!(", "[Api;"].iter().any(|mark| text.contains(mark))) {
            selection.chosen.fresh.extend(TABLES.map(|binary| (binary.to_owned(), Part::Whole)));
        }
        // 足したファイルは、今ある試験が通らない: 読み込む行や呼ぶ所を変えれば、そちらで選ぶ。通る関数の無いファイルから crate の全てに
        // 広げると、新しいモジュールを一つ足した PR が全ての試験を走らせる (PR 1636 の sake-testkit/src/outside.rs)。
        // 土台の src だけ。build.rs の作る表は `guests::TOOLS` が標本で確かめる。
        if SUPPORT.contains(&package) && inside.starts_with("src/") && file.old.is_some() {
            selection.chosen.known.extend(supported(map, file, package));
        }
        if inside.starts_with("src/") {
            if !ends(&file.path, &["rs"]) {
                selection.readers(&file.path);
            }
            selection.source(file, package)?;
        } else if inside.starts_with("tests/") {
            selection.integration(file);
        } else if inside == "Cargo.toml" || inside == "build.rs" || inside.starts_with("build/") {
            // ビルドが作る表と、依存の設定は crate のどこにも効く。
            selection.groups.push(map.through_folder(&format!("crates/{package}/")));
        }
    }
    if change.touches(&SETTINGS) {
        selection.groups.push(map.tests().cloned().collect());
    }
    if change.touches(&guests::TOOLS) {
        selection.groups.push(map.tests().filter(|test| test.binary.starts_with("sake::")).cloned().collect());
    }
    if change.files.iter().any(|file| file.path.strip_prefix("crates/").and_then(|path| path.split_once('/')).is_some_and(|(package, _)| package != LINT && saved(file, package))) {
        selection.openers();
    }
    let changed = guests::changed(change, repo)?;
    for (name, tests) in selection.guests(&changed.own) {
        if tests.is_empty() {
            selection.chosen.fresh.insert((GUESTS.to_owned(), Part::Module(name)));
        }
        selection.chosen.known.extend(tests);
    }
    let through = selection.guests(&changed.through).into_values().flatten().collect();
    selection.groups.push(through);
    if change.touches(&["guest/linux/"]) {
        selection.chosen.known.extend(map.tests().filter(|test| test.binary.starts_with("sake-linux::") || test.binary == "sake-cli::linux").cloned());
    }
    if change.touches(&["node/", &format!("crates/{NODE}/")]) {
        selection.chosen.fresh.extend(repo.targets(NODE)?.tests.into_iter().map(|name| (format!("{NODE}::{name}"), Part::Whole)));
    }
    let documents: Vec<&str> = change.paths().filter(|path| path.starts_with("docs/")).collect();
    if !documents.is_empty() {
        for (_, binary, function) in selection.mentions(|line| documents.iter().filter(|path| line.contains(**path)).map(|path| (*path).to_owned()).collect()) {
            selection.chosen.known.extend(selection.there(&binary, function.as_deref()).0);
        }
    }
    let Selection { mut chosen, groups, .. } = selection;
    let weights = map.weights();
    let swept = swept(&groups);
    chosen.known.extend(swept);
    sample(groups, &mut chosen.known, |test| &test.binary, |test| weights.get(test).copied().unwrap_or(0));
    // 消した実行ファイルは走らせられない。
    let mut targets = BTreeMap::new();
    for binary in chosen.known.iter().map(|test| test.binary.clone()).chain(chosen.fresh.iter().map(|(binary, _)| binary.clone())).collect::<BTreeSet<_>>() {
        let (package, name) = binary.split_once("::").unwrap_or((&binary, ""));
        let made = if repo.files.contains_key(&format!("crates/{package}/Cargo.toml")) { repo.targets(package)? } else { Targets::default() };
        let there = match name.strip_prefix("bin/") {
            Some(program) => made.programs.contains(program),
            None if name.is_empty() => made.library,
            None => made.tests.contains(name),
        };
        targets.insert(binary, there);
    }
    let there = |binary: &String| targets.get(binary) == Some(&true);
    chosen.known.retain(|test| there(&test.binary));
    chosen.fresh.retain(|(binary, _)| there(binary));
    Ok(Choice::Some(chosen))
}

/// 変えたソースの文書に試験 (doctest) のある crate。
#[must_use]
pub fn documented(change: &Change) -> BTreeSet<String> {
    let sources = change.files.iter().filter_map(|file| Some((code::module(&file.path)?.0, file.new.as_deref()?)));
    sources.filter(|(package, text)| *package != LINT && text.contains("```")).map(|(package, _)| package.to_owned()).collect()
}

/// 一度の nextest で作って走らせるもの。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Batch {
    /// 作る crate と実行ファイル。
    pub build: BTreeSet<String>,
    /// 走らせる試験の絞り込みの式。どれかに合う試験が走る。
    pub filters: Vec<String>,
}

/// libm の既定の feature を足し合わせる、小さい crate。ワークスペースの全てを作ったときと feature がそろわないと、wasmi を別に作り直す。
const UNIFIER: &str = "sake-mpeg1";
/// sake の単体試験を、ライブラリと一度に作って走らせる crate と feature (sake の試験の実行ファイルは crate の全てをもう一度コンパイルする)。
const LINKED: (&str, &str, &str) = ("sake", "sake-unit", "sake-unit/linked");
/// 一つの引数の長さの目安 (バイト)。Linux は 128 KiB 以上の引数を受けない (`MAX_ARG_STRLEN`)。
const ARGUMENT: usize = 100_000;

/// `terms` を順に ` or ` でつないだ列。どれも `limit` バイトまでに分ける (一つで超える語はそれだけの列)。
fn joined(terms: impl IntoIterator<Item = String>, limit: usize) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for term in terms {
        match parts.last_mut() {
            Some(part) if [part, " or ", &term].iter().map(|text| text.len()).sum::<usize>() <= limit => {
                part.push_str(" or ");
                part.push_str(&term);
            }
            _ => parts.push(term),
        }
    }
    parts
}

impl Picked {
    /// 走らせる順の組: 単体試験と、名前のある実行ファイル。`--lib` は選んだ全ての crate に効くので、一度に渡すと、sake の結合試験のために選んだ sake の
    /// 単体試験まで作る。どちらの組も、同じ sake を使うように feature をそろえる。
    #[must_use]
    pub fn batches(&self) -> Vec<Batch> {
        let mut terms: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for test in &self.known {
            terms.entry(&test.binary).or_default().push(format!("test(={})", test.name));
        }
        for (binary, part) in &self.fresh {
            terms.entry(binary).or_default().push(match part {
                Part::Function(name) => format!("test(/(^|::){name}$/)"),
                Part::Module(name) => format!("test(/^{name}::/)"),
                Part::Whole => "all()".to_owned(),
            });
        }
        let (whole, runner, feature) = LINKED;
        let (mut units, mut others) = (Batch::default(), Batch::default());
        for (binary, terms) in terms {
            let (package, name) = if binary == whole { (runner, "unit") } else { binary.split_once("::").unwrap_or((binary, "")) };
            let (batch, target) = match name.strip_prefix("bin/") {
                Some(program) => (&mut others, format!("--bin={program}")),
                None if name.is_empty() => (&mut units, "--lib".to_owned()),
                None => (&mut others, format!("--test={name}")),
            };
            batch.build.extend([target, format!("--package={package}"), format!("--package={UNIFIER}"), format!("--package={runner}"), format!("--features={feature}")]);
            let id = if name.is_empty() { package.to_owned() } else { format!("{package}::{name}") };
            batch.filters.extend(joined(terms, ARGUMENT).into_iter().map(|part| format!("--filterset=binary_id(={id}) and ({part})")));
        }
        [units, others].into_iter().filter(|batch| !batch.filters.is_empty()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::change::edit;
    use crate::map::{map, test};
    use crate::pick::SAMPLE;
    use crate::repo::repo;

    const LIB: &str = "crates/sake/src/lib.rs";
    const MENU: &str = "crates/sake/src/win/menu.rs";
    const MENU_TEXT: &str = "const LIMIT: u32 = 4;\n\npub fn draw(x: u32) -> u32 {\n    x + LIMIT\n}\n\nfn pick(x: u32) -> u32 {\n    x\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn draws() {\n        go();\n    }\n}\n";
    const PICKS: &str = "mod menu {\n    #[test]\n    fn picks() {\n        go();\n    }\n}\n";
    const DRAWS: &str = "sake win::menu::tests::draws";
    const ALPHA: &str = "sake::guests alpha::the_default_host_matches_windows";
    const BETA: &str = "sake::guests beta::the_default_host_matches_windows";
    const PICK: &str = "sake::menu menu::picks";

    fn table() -> Map {
        let (draw, pick, run) = ("crates/sake/src/win/menu.rs|draw", "crates/sake/src/win/menu.rs|pick", "crates/sake/src/lib.rs|run");
        map(&[(DRAWS, &[draw]), (ALPHA, &[draw, pick, run]), (BETA, &[run]), (PICK, &[pick])])
    }

    const FILES: [(&str, &str); 15] = [
        ("crates/sake/tests/table.rs", "#[test]\nfn all_rows() {\n    include_str!(\"../src/list.tsv\");\n}\n"),
        ("crates/sake/tests/exports.rs", ""),
        (LIB, ""),
        ("crates/sake/Cargo.toml", ""),
        ("crates/sake/tests/menu.rs", PICKS),
        ("crates/sake/tests/saves.rs", ""),
        ("crates/sake/tests/guests.rs", "#[path = \"common/scenario.rs\"]\nmod scenario;\n"),
        ("crates/sake/tests/common/scenario.rs", "fn go() {}\n"),
        ("crates/sake-node/Cargo.toml", ""),
        ("crates/sake-node/tests/node.rs", ""),
        ("guest/guests.toml", "[[guest]]\nname = \"alpha\"\n\n[[guest]]\nname = \"beta\"\n\n[[guest]]\nname = \"new\"\n"),
        ("guest/alpha.c", "#include \"user.h\"\n"),
        ("guest/beta.c", ""),
        ("guest/user.h", ""),
        (MENU, MENU_TEXT),
    ];

    /// 変えたファイルで選ぶ試験を、文で。
    fn picked(files: Vec<File>, table: &Map) -> Result<Vec<String>, String> {
        let mut sources = repo(&FILES);
        for file in &files {
            sources.files.insert(file.path.clone(), Repo::wanted(&file.path).then(|| file.new.clone().unwrap_or_default()));
            if file.new.is_none() {
                sources.files.remove(&file.path);
            }
        }
        match select(&Change { files }, Some(table), &sources)? {
            Choice::All => Ok(vec!["ALL".to_owned()]),
            Choice::Some(picked) => Ok(picked.known.iter().map(|test| format!("{} {}", test.binary, test.name)).chain(picked.fresh.iter().map(|(binary, part)| format!("{binary} {part:?}"))).collect()),
        }
    }

    fn check(file: File, wanted: &[&str]) {
        let shown = format!("{file:?}");
        assert_eq!(picked(vec![file], &table()), Ok(wanted.iter().map(|row| (*row).to_owned()).collect()), "{shown}");
    }

    fn menu(from: &str, to: &str) -> File {
        edit(MENU, Some(MENU_TEXT), Some(&MENU_TEXT.replace(from, to)))
    }

    #[test]
    fn only_the_contract_filler_this_change_adds_fails() {
        let filled = "/// # 契約\n/// - 失敗: 何も変えない\nfn f() {}\n";
        let table = repo(&[("docs/filler-pending.txt", "sake\n")]);
        let check = |path: &str, old: Option<&str>, new: &str| filler(&Change { files: vec![edit(path, old, Some(new))] }, &table).is_ok();
        assert!(!check("crates/sake-a/src/a.rs", Some("fn f() {}\n"), filled));
        assert!(!check("crates/sake-a/src/b.rs", None, filled));
        assert!(check("crates/sake-a/src/a.rs", Some(filled), filled));
        assert!(check("crates/sake/src/a.rs", None, filled));
        assert!(check("crates/sake-a/src/a.rs", None, "fn f() {}\n"));
    }

    #[test]
    fn a_changed_function_selects_the_tests_that_reach_it() {
        check(menu("    x\n", "    x + 1\n"), &[ALPHA, PICK]);
        check(menu("= 4", "= 5"), &[DRAWS, ALPHA, PICK]);
        check(menu("go()", "come()"), &[DRAWS]);
        check(edit(MENU, Some(MENU_TEXT), None), &[DRAWS, ALPHA, PICK]);
        check(edit("crates/sake/src/win/table.rs", Some("const A: u32 = 1;\n"), Some("const A: u32 = 2;\n")), &[DRAWS, ALPHA, PICK]);
        check(edit("README.md", Some("a"), Some("b")), &[]);
        check(edit("crates/sake-lint/src/lib.rs", Some("a"), Some("b")), &[]);
        for path in ["crates/sake/build.rs", "crates/sake/build/table.rs"] {
            check(edit(path, Some("a"), Some("b")), &[DRAWS, ALPHA, BETA, PICK]);
        }
    }

    #[test]
    fn a_changed_saved_type_opens_the_earlier_saves() {
        let state = "#[derive(Save)]\nstruct State {\n    #[save(1)]\n    refs: u32,\n}\n";
        let changed = |path: &str, old: &str, new: &str| picked(vec![edit(path, Some(old), Some(new))], &table()).is_ok_and(|picked| SAVES.1.iter().all(|test| picked.contains(&format!("sake::saves Function({test:?})"))));
        assert!(changed("crates/sake-dsound/src/lib.rs", state, &state.replace("u32", "u64")));
        assert!(changed("crates/sake-dsound/src/lib.rs", state, ""));
        assert!(changed("crates/sake-gl/src/names.rs", "impl Save for Name {}\n", "impl Save for Name { }\n"));
        assert!(changed("crates/sake-save/src/values.rs", "a\n", "b\n"));
        assert!(changed(LEDGER, "save = u32;\n", "save = u32;\nnext.gl = u8;\n"));
        assert!(!changed("crates/sake-dsound/src/lib.rs", "a\n", "b\n"));
        // 試験の名前を変えたら、ここも変える。
        assert!(SAVES.1.iter().all(|test| include_str!("../../sake/tests/saves.rs").contains(&format!("fn {test}()"))));
        assert!(include_str!("../../sake/tests/saves.rs").contains(LEDGER.trim_start_matches("crates/sake/tests/")));
    }

    #[test]
    fn a_changed_saved_type_runs_the_samples_beside_other_types() {
        let samples = "#[test]\nfn an_older_save_still_opens() {}\n";
        let state = "#[derive(Save)]\nstruct State {\n    #[save(1)]\n    refs: u32,\n}\n";
        let found = |text: &str| picked(vec![edit("crates/sake/src/win/pipe.rs", Some(text), Some(&text.replace("u32", "u64"))), edit("crates/sake/src/win/pending/tests.rs", None, Some(samples))], &table()).is_ok_and(|picked| picked.contains(&"sake Function(\"an_older_save_still_opens\")".to_owned()));
        assert!(found(state));
    }

    #[test]
    fn a_changed_table_runs_the_tests_beside_its_reader() {
        let reader = "const TABLE: &str = include_str!(\"apis.tsv\");\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn every_row_is_whole() {}\n}\n";
        let files = vec![edit("crates/sake/src/win/apis.tsv", Some("a"), Some("b")), edit("crates/sake/src/win/apis.rs", None, Some(reader))];
        assert!(picked(files, &table()).is_ok_and(|picked| picked.contains(&"sake Function(\"every_row_is_whole\")".to_owned())));
    }

    #[test]
    fn a_changed_test_support_runs_every_test_that_passes_it() {
        let names: Vec<String> = (0..40).map(|at| format!("sake::guests g{at:02}::the_default_host_matches_windows")).collect();
        let write = "crates/sake-host-fake/src/lib.rs|write";
        let rows: Vec<(&str, &[&str])> = names.iter().map(|name| (name.as_str(), std::slice::from_ref(&write))).collect();
        let changed = edit("crates/sake-host-fake/src/lib.rs", Some("fn write() {\n    1;\n}\n"), Some("fn write() {\n    2;\n}\n"));
        assert_eq!(picked(vec![changed], &map(&rows)).map(|picked| picked.len()), Ok(names.len()));
        // 宣言を足しただけなら、どの試験の結果も変わらない。表に無い関数を足したら、ファイルを通る全て。
        let grown = |more: &str| edit("crates/sake-host-fake/src/lib.rs", Some("fn write() {\n    1;\n}\n"), Some(&format!("fn write() {{\n    1;\n}}\n{more}")));
        assert_eq!(picked(vec![grown("pub struct Added;\n")], &map(&rows)).map(|picked| picked.len()), Ok(0));
        assert_eq!(picked(vec![grown("fn flush() {\n    2;\n}\n")], &map(&rows)).map(|picked| picked.len()), Ok(names.len()));
        // 足したファイルは、今ある試験が通らない。
        let added = edit("crates/sake-host-fake/src/outside.rs", None, Some("pub fn answer() {}\n"));
        assert_eq!(picked(vec![added], &map(&rows)).map(|picked| picked.len()), Ok(0));
        // crate の名前を変えたら、ここも変える。
        let manifests = [include_str!("../../sake-dst/Cargo.toml"), include_str!("../../sake-dst-unix/Cargo.toml"), include_str!("../../sake-dst-windows/Cargo.toml"), include_str!("../../sake-harness/Cargo.toml"), include_str!("../../sake-host-fake/Cargo.toml"), include_str!("../../sake-runner/Cargo.toml"), include_str!("../../sake-testkit/Cargo.toml")];
        assert!(SUPPORT.iter().zip(manifests).all(|(name, manifest)| manifest.contains(&format!("name = \"{name}\""))));
    }

    #[test]
    fn every_guest_through_a_changed_function_runs_on_the_default_host() {
        let through = |count: usize| {
            let names: Vec<String> = (0..count).map(|at| format!("sake::guests g{at:03}{DEFAULT_HOST}")).collect();
            let rows: Vec<(&str, &[&str])> = names.iter().map(|name| (name.as_str(), ["crates/sake/src/win/menu.rs|pick"].as_slice())).collect();
            picked(vec![menu("    x\n", "    x + 1\n")], &map(&rows)).map(|picked| picked.len())
        };
        // (MENU の表に無い試験 `draws` が 1 本加わる。)
        assert_eq!(through(SWEPT), Ok(SWEPT + 1));
        // 収まらない組は標本。
        assert_eq!(through(SWEPT + 1), Ok(SAMPLE + 1));
    }

    #[test]
    fn a_changed_function_table_runs_the_tests_of_the_whole_table() {
        let row = edit("crates/sake/src/win/menu.rs", Some(MENU_TEXT), Some(&format!("{MENU_TEXT}pub static APIS: [Api; 1] = [row!(User32, \"Draw\", draw)];\n")));
        let leaf = edit("crates/sake/src/win/menu.rs", Some(MENU_TEXT), Some(&format!("{MENU_TEXT}    api!(Comctl32, \"Draw\", draw),\n")));
        for row in [row, leaf] {
            assert!(picked(vec![row], &table()).is_ok_and(|picked| picked.contains(&"sake::exports Whole".to_owned())));
        }
        let sources = [include_str!("../../sake/tests/exports.rs"), include_str!("../../sake/tests/ordinals.rs"), include_str!("../../sake-windows/tests/shelf.rs")];
        assert!(sources.iter().all(|source| source.contains("SHELF")));
    }

    #[test]
    fn a_table_read_by_an_integration_test_runs_that_test() {
        let rows = edit("crates/sake/src/list.tsv", Some("a\n"), Some("a\nb\n"));
        assert!(picked(vec![rows], &table()).is_ok_and(|picked| picked.contains(&"sake::table Function(\"all_rows\")".to_owned())));
    }

    #[test]
    fn a_ceiling_of_an_untouched_crate_is_not_lowered() {
        let lowered = edit("architecture.toml", Some("[component.sake]\ncalculations = 5\nunproven = 1\n"), Some("[component.sake]\ncalculations = 4\n"));
        let held = |files: Vec<File>| tightened(&Change { files });
        assert!(held(vec![lowered.clone()]).is_err());
        for with in [MENU, "crates/sake-lint/src/purity.rs"] {
            assert!(held(vec![lowered.clone(), edit(with, Some(MENU_TEXT), Some(MENU_TEXT))]).is_ok(), "{with}");
        }
    }

    #[test]
    fn a_ledger_that_forgets_an_earlier_save_is_refused() {
        let kept = |new: Option<&str>| picked(vec![edit(LEDGER, Some("save = { 1 u32, };\n"), new)], &table()).map(|_| ());
        assert_eq!(kept(Some("save = { 1 u64, 2? u8, };\n")), Ok(()));
        for new in [Some("save = { 2 u32, };\n"), Some("save = u32"), Some(""), None] {
            assert!(kept(new).is_err(), "{new:?}");
        }
        assert_eq!(picked(vec![edit(LEDGER, None, Some("save = u32;\n"))], &table()).map(|_| ()), Ok(()));
    }

    #[test]
    fn a_test_the_map_does_not_know_runs_by_its_name() {
        check(menu("mod tests {\n", "mod tests {\n    #[test]\n    fn again() {\n        go();\n    }\n"), &["sake Function(\"again\")"]);
        check(edit("crates/sake/tests/more.rs", None, Some(PICKS)), &["sake::more Function(\"picks\")", "sake::more Whole"]);
        check(edit("crates/sake/tests/menu.rs", Some(PICKS), Some(&PICKS.replace("go", "come"))), &[PICK]);
        check(edit("crates/sake/tests/menu.rs", Some(PICKS), None), &[]);
    }

    #[test]
    fn helpers_and_data_of_tests_select_their_binaries() {
        check(edit("crates/sake/tests/common/scenario.rs", Some("fn go() {\n    1;\n}\n"), Some("fn go() {\n    2;\n}\n")), &[ALPHA, BETA]);
        check(edit("crates/sake/tests/menu/data.txt", Some("a"), Some("b")), &[PICK]);
    }

    #[test]
    fn a_guest_selects_the_tests_that_run_it() {
        check(edit("guest/beta.golden", Some("a"), Some("b")), &[BETA]);
        check(edit("guest/user.h", Some("a"), Some("b")), &[ALPHA]);
        check(edit("guest/new.c", None, Some("a")), &["sake::guests Module(\"new\")"]);
        // 足したゲストの名前を一覧に書いた行からは、ゲストの実行ファイルの全てに広げない。
        let listed = vec![edit("crates/sake/tests/guests.rs", Some(""), Some("const LISTED: [&str; 1] = [\"new\"];\n")), edit("guest/new.c", None, Some("a"))];
        assert_eq!(picked(listed, &table()), Ok(vec!["sake::guests Module(\"new\")".to_owned()]));
        let mentioned = |body: &str| picked(vec![edit("crates/sake/tests/menu.rs", None, Some(body)), edit("guest/beta.c", Some(""), Some("b"))], &table()).unwrap_or_default().contains(&PICK.to_owned());
        assert!(mentioned("mod menu {\n    #[test]\n    fn picks() {\n        go(BETA_GOLDEN);\n    }\n}\n"));
        assert!(mentioned("mod menu {\n    #[test]\n    fn picks() {\n        go(\"beta\");\n    }\n}\n"));
        assert!(guest_words("go(\"betas\", beta, BETAS, \"a beta\")", &BTreeSet::from(["beta".to_owned()])).is_empty());
    }

    #[test]
    fn the_node_host_the_documents_and_the_toolchain_select_their_users() {
        check(edit("node/run.mjs", Some("a"), Some("b")), &["sake-node::node Whole"]);
        check(edit("rust-toolchain.toml", Some("a"), Some("b")), &["ALL"]);
        assert_eq!(select(&Change::default(), None, &repo(&FILES)), Ok(Choice::All));
        let text = PICKS.replace("go()", "include_str!(\"../../../docs/table.tsv\")");
        let files = vec![edit("crates/sake/tests/menu.rs", Some(&text), Some(&text)), edit("docs/table.tsv", Some("a"), Some("b"))];
        assert_eq!(picked(files, &table()), Ok(vec![PICK.to_owned()]));
    }

    #[test]
    fn a_wide_change_is_sampled() {
        let names: Vec<String> = (0..100).map(|at| format!("sake::guests g{at:03}::x")).collect();
        let rows: Vec<(&str, &[&str])> = names.iter().map(|name| (name.as_str(), &["crates/sake/src/win/menu.rs|draw"][..])).collect();
        for file in [menu("x + LIMIT", "x"), edit("Cargo.lock", Some("a"), Some("b")), edit("crates/sake-guestbuild/src/lib.rs", Some("a"), Some("b"))] {
            assert_eq!(picked(vec![file], &map(&rows)).unwrap_or_default().iter().filter(|name| names.contains(name)).count(), SAMPLE);
        }
    }

    #[test]
    fn the_arguments_name_each_picked_test() {
        let picked = Picked {
            known: [DRAWS, PICK, "sake-cli::bin/sake linux::waits", "sake-cpu alu::adds"].map(test).into(),
            fresh: BTreeSet::from([("sake-cpu".to_owned(), Part::Function("new".to_owned())), ("sake::guests".to_owned(), Part::Module("new".to_owned())), ("sake::more".to_owned(), Part::Whole)]),
        };
        let batches = picked.batches();
        let [units, others] = &batches[..] else { panic!("{batches:?}") };
        assert_eq!(units.build.iter().map(String::as_str).collect::<Vec<_>>(), ["--features=sake-unit/linked", "--lib", "--package=sake-cpu", "--package=sake-mpeg1", "--package=sake-unit"]);
        assert_eq!(units.filters, ["--filterset=binary_id(=sake-cpu) and (test(=alu::adds) or test(/(^|::)new$/))"]);
        // sake の単体試験は sake-unit が走らせる。
        assert!(["--bin=sake", "--package=sake", "--package=sake-cli", "--test=guests", "--test=menu", "--test=more", "--test=unit"].iter().all(|word| others.build.contains(*word)) && !others.build.contains("--lib"));
        assert_eq!(
            others.filters,
            [
                "--filterset=binary_id(=sake-unit::unit) and (test(=win::menu::tests::draws))",
                "--filterset=binary_id(=sake-cli::bin/sake) and (test(=linux::waits))",
                "--filterset=binary_id(=sake::guests) and (test(/^new::/))",
                "--filterset=binary_id(=sake::menu) and (test(=menu::picks))",
                "--filterset=binary_id(=sake::more) and (all())"
            ]
        );
        assert_eq!(Picked::default().batches(), []);
    }

    #[test]
    fn a_long_choice_is_split_into_arguments_linux_accepts() {
        assert_eq!(joined(["aa", "bb", "cc", "dddddddddd"].map(str::to_owned), 8), ["aa or bb", "cc", "dddddddddd"]);
    }

    #[test]
    fn only_changed_sources_with_examples_run_doctests() {
        let change = Change { files: vec![edit(LIB, None, Some("/// ```\n")), edit("crates/a/src/lib.rs", None, Some("//\n")), edit("crates/b/src/lib.rs", Some("```"), None)] };
        assert_eq!(documented(&change), BTreeSet::from(["sake".to_owned()]));
    }
}
