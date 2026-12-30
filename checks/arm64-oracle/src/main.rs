//! Arm の公式の擬似コードから作られたモデルと、sake-arm64 の参照実行器を比べる。
//!
//! - `arm64-oracle record`: モデルの答えを crates/sake-arm64/tests/arm64/model.txt に記録する。
//! - `arm64-oracle compare 件数 種`: 違う語と状態を、モデルとじかに比べる。
//! - `arm64-oracle one 語 種`: 一つの語の答えを並べて書く。
//! - `arm64-oracle spec`: Kani の証明が読む式を書き出す ([`isla`])。
//! - `arm64-oracle encodings Instructions.json`: 命令の形の表を書き出す ([`forms`])。

#[path = "../../../crates/sake-arm64/tests/arm64/cases.rs"]
mod cases;
mod forms;
mod isla;
mod model;
#[path = "../../../crates/sake-arm64/tests/arm64/numbers.rs"]
mod numbers;
mod smt;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cases::{CODE, DATA, Machine, changes, stop, touches_memory};
use numbers::Numbers;
use model::{Model, Silent};
use sake_arm64::decode::decode;
use sake_guestbuild::tool::{read, write};

/// 記録で、一つの形ごとに作る語の数。
const PER_FORM: u64 = 24;
/// 記録で、形に依らずに作る語の数。
const ANY: u64 = 2500;

const fn field(word: u32, low: u32, count: u32) -> u32 {
    word >> low & ((1 << count) - 1)
}

/// 仕様が、結果を一つに決めない組か (書き込み先が重なる)。sake は未定義にし、モデルは値を定めない。
const fn unpredictable(word: u32) -> bool {
    let (rt, rn, rt2, rs) = (field(word, 0, 5), field(word, 5, 5), field(word, 10, 5), field(word, 16, 5));
    let load = field(word, 22, 1) == 1;
    if field(word, 26, 1) == 1 {
        // SIMD のレジスタは番地のレジスタと重ならない。
        return field(word, 27, 3) == 0b101 && load && rt == rt2;
    }
    match (field(word, 27, 3), field(word, 23, 2)) {
        // 続く二つの読み書き。
        (0b101, mode) => (load && rt == rt2) || (mode % 2 == 1 && rn != 31 && (rt == rn || rt2 == rn)),
        // 書き戻す読み書き。
        (0b111, 0 | 1) => field(word, 21, 1) == 0 && word >> 10 & 1 == 1 && rn != 31 && rt == rn,
        // 排他の読み書き。
        (0b001, 0) if load => field(word, 21, 1) == 1 && rt == rt2,
        (0b001, 0) => rs == rt || (rs == rn && rn != 31) || (field(word, 21, 1) == 1 && rs == rt2),
        _ => false,
    }
}

/// 命令の形: 決まったビットと、その値。
struct Form {
    mask: u32,
    bits: u32,
}

/// この CPU にある命令の形。
fn forms(root: &Path) -> Vec<Form> {
    let bits = |form: &str, one: &str| u32::from_str_radix(&form.replace('x', one), 2).unwrap();
    let present = forms::present(root).unwrap_or_else(|why| panic!("{why}"));
    present.iter().map(|(_, form)| Form { mask: !(bits(form, "1") ^ bits(form, "0")), bits: bits(form, "0") }).collect()
}

/// 乱数の語。
fn random(numbers: &mut Numbers) -> u32 {
    u32::try_from(numbers.next() >> 32).unwrap()
}

/// 形 `form` の語。PC からの距離で読む命令は、データに届く距離にする。
fn word_of(form: &Form, numbers: &mut Numbers) -> u32 {
    let word = form.bits | (random(numbers) & !form.mask);
    if form.mask >> 24 == 0xFF && field(word, 27, 3) == 0b011 && touches_memory(word) {
        let offset = u32::try_from((DATA - CODE) / 4 + numbers.below(0xB00)).unwrap();
        return word & !(0x7_FFFF << 5) | offset << 5;
    }
    word
}

/// モデルが、後の機能の有無を調べずに実行する形か (Arm の命令の表では、機能が無ければ無い命令である)。
///
/// 番地をずらす順序つきの読み書き (FEAT_LRCPC2 の LDAPUR・STLUR など) と、FEAT_LRCPC の LDAPR と、FEAT_LOR の STLLR・LDLAR と、下の名前のシステムの命令。
const fn unchecked(word: u32) -> bool {
    if word >> 24 != 0xD5 {
        return word & 0x3B20_0000 == 0x1900_0000 || word & 0x3FA0_8000 == 0x0880_0000 || word & 0x3FFF_FC00 == 0x38BF_C000;
    }
    // op0・op1・CRn・CRm・op2。
    let name = (field(word, 19, 2), field(word, 16, 3), field(word, 12, 4), field(word, 8, 4), field(word, 5, 3));
    matches!(
        name,
        // FEAT_MTE の DC GVA・GZVA と、タグつきのキャッシュの操作。
        (1, 3, 7, 4 | 10 | 12 | 13 | 14, 3..=5)
        // FEAT_GCS の GCSPOPM・GCSSS1・GCSSS2。
        | (1, 3, 7, 7, 1..=3)
        // FEAT_DPB と FEAT_DPB2 の DC CVAP・CVADP。
        | (1, 3, 7, 12 | 13, 1)
        // FEAT_DIT の DIT、FEAT_SSBS の SSBS、FEAT_MTE の TCO。
        | (3, 3, 4, 2, 5..=7)
        // FEAT_CSV2_2 の SCXTNUM_EL0 (モデルは例外を EL1 でない所へ送る)。
        | (3, 3, 13, 0, 7)
        // FEAT_PMUv3 の PMUSERENR_EL0。
        | (3, 3, 9, 14, 0)
        // FEAT_AMUv1 の AMUSERENR_EL0。
        | (3, 3, 13, 2, 3)
        // FEAT_ECV の CNTVCTSS_EL0。
        | (3, 3, 14, 0, 6)
    )
}

/// FEAT_FP16 の、半精度と固定小数点とのベクトルの変換と、半精度のベクトルの FMOV (即値)。命令の表は、幅や形を表す欄を
/// 他の命令と分けない。
const fn half(word: u32) -> bool {
    word & 0x9FF8_FC00 == 0x0F00_FC00
        || word & 0x8FF0_0400 == 0x0F10_0400 && matches!(field(word, 11, 5), 0b11100 | 0b11111)
}

/// モデルが答えずに止まる命令か。8 ビットの要素の ADDV で、集める関数 (Reduce) の、足し算には関わらない表明が破れる。
/// sake-arm64 の試験 byte_sums_are_the_low_bits_of_the_widening_sums が、UADDLV との関係で確かめる。
const fn silent(word: u32) -> bool {
    word & 0xBFFF_FC00 == 0x0E31_B800
}

/// 比べられる語か。
///
/// 浮動小数点と SIMD では、モデルは多くの命令で FEAT_FP16 の有無を調べない。表に無い語を sake が受け取らないことは、
/// sake-arm64 の試験 encodings が確かめる。
fn comparable(forms: &[Form], word: u32) -> bool {
    // CNTVCT_EL0 の値は外の時計が決める。
    let timer = word & !0x1F == 0xD53B_E040;
    let listed = field(word, 25, 3) != 0b111 || forms.iter().any(|form| word & form.mask == form.bits);
    listed && !timer && !unpredictable(word) && !unchecked(word) && !half(word) && !silent(word)
}

/// 利用者のコードから見えるシステムレジスタと操作の名前を、一つずつ全て。
fn system_words() -> impl Iterator<Item = u32> {
    (0..1 << 17).map(|name| 0xD500_0000 | name << 5 | 1).filter(|word| field(*word, 19, 2) != 0)
}

/// モデルの答えの文。
fn answer_of(model: &mut Model, path: &Path, start: &Machine) -> String {
    match model.step(start) {
        Ok((end, exit)) => format!("{}{}", stop(exit), changes(start, &end)),
        // 実装が決める SYS と SYSL の番号。この CPU には無いので、未定義と同じである。
        Err(Silent::Unspecified) if start.word >> 24 == 0xD5 => format!(" undefined pc={:x}", start.cpu.pc),
        Err(silent) => {
            *model = Model::spawn(path);
            format!(" {silent:?}")
        }
    }
}

/// 参照実行器の答えの文。
fn ours(start: &Machine) -> String {
    let (end, exit) = start.clone().step();
    format!("{}{}", stop(exit), changes(start, &end))
}

fn record(root: &Path, path: &Path) {
    let mut model = Model::spawn(path);
    let mut numbers = Numbers::new(0xA64);
    let mut words = Vec::new();
    let forms = forms(root);
    for form in &forms {
        for _ in 0..PER_FORM {
            words.push(word_of(form, &mut numbers));
        }
    }
    words.extend((0..ANY).map(|_| random(&mut numbers)));
    // EL0 で使える名前と、その隣。残りは compare が確かめる。
    words.extend(system_words().filter(|&word| {
        decode(word).is_some() || (field(word, 16, 3) == 3 && numbers.below(16) == 0)
    }));
    let mut text = String::from(
        "# Arm の公式の擬似コードから作られた Sail のモデルの答え。checks/arm64-oracle の record が書く。手で直さない。\n# 語 種 [止まった理由] [変わったもの]。始めの状態は語と種から cases.rs が作る。\n",
    );
    let mut different = 0;
    for word in words.into_iter().filter(|&word| comparable(&forms, word)) {
        let seed = numbers.below(0x1_0000);
        let start = Machine::start(word, seed);
        let expected = answer_of(&mut model, path, &start);
        if ours(&start) != expected {
            different += 1;
            println!("{word:08x} {seed:x}\n  モデル:{expected}\n  sake  :{}", ours(&start));
        }
        writeln!(text, "{word:08x} {seed:x}{expected}").unwrap();
    }
    std::fs::write(root.join("crates/sake-arm64/tests/arm64/model.txt"), text).unwrap();
    println!("記録した。参照実行器と違うのは {different} 件");
}

/// 多くは表の形から、残りは全ての語とシステムの群から選んだ語。
fn any_word(forms: &[Form], numbers: &mut Numbers) -> u32 {
    match numbers.below(16) {
        0 => random(numbers),
        1 => 0xD500_0000 | u32::try_from(numbers.below(1 << 22)).unwrap(),
        _ => word_of(&forms[usize::try_from(numbers.below(u64::try_from(forms.len()).unwrap())).unwrap()], numbers),
    }
}

/// 一つの列で比べ、違ったものの文を返す。システムの名前は、`workers` 個の列で分けて全てを比べる。
fn compare_some(root: &Path, path: &Path, count: u64, seed: u64, (at, workers): (usize, usize)) -> Vec<String> {
    let forms = forms(root);
    let mut model = Model::spawn(path);
    let mut numbers = Numbers::new(seed);
    let mut wrong = Vec::new();
    let mut system = system_words().skip(at).step_by(workers);
    let mut left = count;
    loop {
        let word = if let Some(word) = system.next() {
            word
        } else if left > 0 {
            left -= 1;
            any_word(&forms, &mut numbers)
        } else {
            return wrong;
        };
        if !comparable(&forms, word) {
            continue;
        }
        let seed = numbers.below(0x1_0000_0000);
        let start = Machine::start(word, seed);
        let (expected, found) = (answer_of(&mut model, path, &start), ours(&start));
        if expected != found {
            wrong.push(format!("{word:08x} {seed:x}\n  モデル:{expected}\n  sake  :{found}"));
        }
    }
}

fn compare(root: &Path, path: &Path, count: u64, seed: u64) -> bool {
    let workers = std::thread::available_parallelism().unwrap().get();
    let each = count.div_ceil(u64::try_from(workers).unwrap());
    let wrong: Vec<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0u64..)
            .zip(0..workers)
            .map(|(lane, at)| scope.spawn(move || compare_some(root, path, each, seed.wrapping_mul(1009).wrapping_add(lane), (at, workers))))
            .collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    });
    println!("システムの名前の全てと {count} 件を種 {seed} で比べ、違うのは {} 件", wrong.len());
    for text in wrong.iter().take(40) {
        println!("{text}");
    }
    wrong.is_empty()
}

/// 命令 `args` を行う。比べて違わなければ真。
fn answer(args: &[&str]) -> Result<bool, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let number = |text: &str, radix| u64::from_str_radix(text, radix).map_err(|error| format!("{text}: {error}"));
    match args {
        ["record"] => record(&root, &model::built(&root)?),
        ["compare", count, seed] => return Ok(compare(&root, &model::built(&root)?, number(count, 10)?, number(seed, 10)?)),
        ["one", word, seed] => {
            let path = model::built(&root)?;
            let start = Machine::start(u32::from_str_radix(word, 16).map_err(|error| format!("{word}: {error}"))?, number(seed, 16)?);
            println!("モデル:{}\nsake  :{}", answer_of(&mut Model::spawn(&path), &path, &start), ours(&start));
        }
        ["spec"] => isla::write_spec(&root)?,
        ["encodings", spec] => write(&root.join(forms::TABLE), &forms::table(&read(Path::new(spec))?)?)?,
        _ => return Err("使い方: arm64-oracle record | compare 件数 種 | one 語 種 | spec | encodings Instructions.json".to_owned()),
    }
    Ok(true)
}

fn main() -> ExitCode {
    sake_guestbuild::tool::main("arm64-oracle", answer)
}
