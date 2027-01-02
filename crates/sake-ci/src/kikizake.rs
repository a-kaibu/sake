//! 固定した kikizake (docs/kikizake.rev) の x86 のゲストを sake (Node で動かす sake_node.wasm) で動かし、Windows の記録と照らす。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sake_ci::recorded::{Case, SUITES, Suite, TOGETHER, comparable};
use sake_guestbuild::record::difference;
use sake_guestbuild::tool::{at, output, read, write};
use sake_guestbuild::{each, run};

const OUT: &str = "target/kikizake";
/// 一つの組を動かす時間の上限 (秒)。
const LIMIT: &str = "600";
/// 出す違いの行の数。
const SHOWN: usize = 36;

/// runner の main を、CRT の初期化を経由せずに引数なしで呼ぶ入口。
///
/// Ubuntu の MinGW は strtod を `__strtod` へ、snprintf を `__ms_vsnprintf` へ振り替える。CRT の起動を結合しないので、ここで Windows の関数を呼ぶ
/// (後の方は CRT の `_vsnprintf` と同じく、収まらないときは入るだけ書いて -1 を返す)。
const START: &str = r"__declspec(dllimport) double strtod(const char *, char **);
double __strtod(const char *s, char **end) { return strtod(s, end); }
typedef __builtin_va_list args;
__declspec(dllimport) int vsprintf(char *, const char *, args);
int __ms_vsnprintf(char *to, unsigned size, const char *format, args a) {
    static char whole[4096];
    int n = vsprintf(whole, format, a);
    for (int i = 0; i <= n && i < (int)size; i++) to[i] = whole[i];
    return n <= (int)size ? n : -1;
}
extern int kz_main(int, char **);
__declspec(dllimport) void __stdcall ExitProcess(unsigned);
void start(void) { ExitProcess(kz_main(0, 0)); }
";

/// 固定した版のファイル。作業木の編集や改行の設定を混ぜない。
fn source(repo: &str, path: &str) -> Result<String, String> {
    let revision = read(Path::new("docs/kikizake.rev"))?;
    let bytes = output(Command::new("git").args(["-C", repo, "show", &format!("{}:{path}", revision.trim())]))?;
    String::from_utf8(bytes).map(|text| text.replace("\r\n", "\n")).map_err(|error| format!("{path}: {error}"))
}

/// 一つの実行ファイルの照合。
struct Part {
    suite: &'static Suite,
    place: PathBuf,
    /// ケースの入力。
    cases: String,
    /// Windows の記録。
    expected: String,
    exit: i32,
}

/// スイートを分けた照合。runner のソースも置く。
fn parts(repo: &str, suite: &'static Suite) -> Result<Vec<Part>, String> {
    let golden = format!("golden/{}-32", suite.name);
    let header = format!("kikizake {}\n", suite.name);
    let (input, answer) = (source(repo, &format!("cases/{}.txt", suite.name))?, source(repo, &format!("{golden}/stdout.txt"))?);
    let answer = answer.strip_prefix(&header).and_then(|rest| rest.strip_suffix("done\n")).ok_or_else(|| format!("{}: 不完全な実機の記録", suite.name))?;
    let exit = source(repo, &format!("{golden}/exit"))?.trim().parse().map_err(|error| format!("{golden}/exit: {error}"))?;
    let mut files = vec!["main.c".to_owned(), "core.h".to_owned()];
    files.extend(suite.modules.contains(&"gdi").then(|| "gdi.h".to_owned()));
    files.extend(suite.modules.iter().map(|module| format!("{module}.c")));
    let files = files.into_iter().map(|name| source(repo, &format!("runner/{name}")).map(|text| (name, text))).collect::<Result<Vec<_>, _>>()?;
    let mut parts = Vec::new();
    for (number, chosen) in suite.chosen(&input, answer)?.chunks(TOGETHER).enumerate() {
        let place = Path::new(OUT).join(suite.name).join(number.to_string());
        fs::create_dir_all(&place).map_err(at(&place))?;
        files.iter().try_for_each(|(name, text)| write(&place.join(name), text))?;
        let whole = |pick: fn(&(Case<'_>, Case<'_>)) -> String| chosen.iter().map(pick).collect::<String>();
        parts.push(Part { suite, place, cases: whole(|(case, _)| case.text.to_owned()), expected: format!("{header}{}done\n", whole(|(_, answer)| answer.text.to_owned())), exit });
    }
    Ok(parts)
}

/// 今の木から作った sake_node.wasm と、それを動かす node/run.mjs。照合はこれでしか動かさない: 置いてある wasm は別の版のことがある。
struct Sake {
    wasm: PathBuf,
    host: PathBuf,
}

impl Sake {
    fn built() -> Result<Self, String> {
        let me = std::env::current_exe().map_err(|error| error.to_string())?;
        run(Command::new("cargo").args(["build", "--profile", "collate", "--locked", "-p", "sake-node", "--target", "wasm32-unknown-unknown"]).env("RUSTC_WRAPPER", &me))?;
        let absolute = |path: &str| std::path::absolute(path).map_err(|error| format!("{path}: {error}"));
        Ok(Self { wasm: absolute("target/wasm32-unknown-unknown/collate/sake_node.wasm")?, host: absolute("node/run.mjs")? })
    }
}

/// 作って動かし、記録と照らす。
fn compared(part: &Part, sake: &Sake) -> Result<(), String> {
    let Part { suite, place, .. } = part;
    write(&place.join("apis.h"), &suite.modules.iter().map(|module| format!("API({module})\n")).collect::<Vec<_>>().concat())?;
    let bytes: Vec<String> = part.cases.bytes().map(|byte| byte.to_string()).collect();
    write(&place.join("cases.h"), &format!("static const char kikizake_cases[] = {{{},0}};", bytes.join(",")))?;
    write(&place.join("start.c"), START)?;
    let mut clang = Command::new(sake_guestbuild::tool("clang"));
    clang.args(["--target=i686-w64-windows-gnu", "--sysroot=/usr/i686-w64-mingw32", "-fuse-ld=lld", "-O2", "-mno-sse"]);
    // 記録は初めの一回の初期化だけを使い、一つのスレッドで動く。どちらの初期化でも WIC の答えは同じ。
    clang.args(["-DCoInitializeEx(reserved,kind)=CoInitialize(reserved)", "-Dmain=kz_main", "-DKIKIZAKE_CASES=\"cases.h\"", &format!("-DKIKIZAKE_SUITE=\"{}\"", suite.name), "main.c"]);
    clang.args(suite.modules.iter().map(|module| format!("{module}.c")));
    clang.args(["start.c", "-nostdlib", "-Wl,--entry,_start", "-lmsvcrt", "-lgdi32", "-luser32", "-lkernel32", "-lole32", "-luuid", "-o", "runner.exe"]);
    run(clang.current_dir(place))?;
    // 製品と同じ V8 で、翻訳したブロックを動かす (参照実行器と同じ出力になることは sake-trials cross が確かめる)。
    let mut run = Command::new("timeout");
    run.arg(LIMIT).arg("node").arg(&sake.host).arg(&sake.wasm).args(["runner.exe", ".", "--steps", "20000000000"]);
    let ran = run.current_dir(place).output().map_err(|error| format!("node: {error}"))?;
    let got = String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n");
    write(&place.join("actual.txt"), &got)?;
    write(&place.join("expected.txt"), &part.expected)?;
    let (got, expected) = (comparable(&got), comparable(&part.expected));
    if got == expected && ran.status.code() == Some(part.exit) {
        return Ok(());
    }
    let shown: Vec<String> = difference(expected.as_bytes(), got.as_bytes()).lines().take(SHOWN).map(str::to_owned).collect();
    let why = format!("{}: 出力か終了コードが記録と違う ({} / {})\n{}\n{}", place.display(), ran.status, part.exit, shown.join("\n"), String::from_utf8_lossy(&ran.stderr));
    eprintln!("{why}");
    Err(why)
}

/// `repo` に取り出した kikizake の記録と照らす。`chosen` が空なら全てのスイート。
pub fn matched(repo: &str, chosen: &[&str]) -> Result<bool, String> {
    if let Some(unknown) = chosen.iter().find(|name| !SUITES.iter().any(|suite| suite.name == **name)) {
        return Err(format!("照合のスイート {unknown} は無い"));
    }
    let suites: Vec<&'static Suite> = SUITES.iter().filter(|suite| chosen.is_empty() || chosen.contains(&suite.name)).collect();
    let all = suites.iter().copied().map(|suite| parts(repo, suite)).collect::<Result<Vec<_>, _>>()?;
    let all: Vec<Part> = all.into_iter().flatten().collect();
    let sake = Sake::built()?;
    let failed = each(&all, |part| compared(part, &sake)).is_err();
    if !failed {
        println!("Windows の記録と {} 件一致", suites.iter().map(|suite| suite.count).sum::<usize>());
    }
    Ok(!failed)
}
