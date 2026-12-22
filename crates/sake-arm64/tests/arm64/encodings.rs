//! 解読を、Arm の機械可読の仕様から作った命令の形の表 (encodings.tsv) と突き合わせる。

use sake_arm64::decode::{Refusal, decode};

use crate::cases::Numbers;

/// 命令の形の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Integer,
    Vector,
    Absent,
}

/// 命令の一つの形。
struct Encoding {
    name: &'static str,
    mask: u32,
    bits: u32,
    kind: Kind,
}

impl Encoding {
    const fn matches(&self, word: u32) -> bool {
        word & self.mask == self.bits
    }
}

fn encodings() -> Vec<Encoding> {
    include_str!("encodings.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let mut columns = line.split('\t');
            let (name, form, kind) = (columns.next().unwrap(), columns.next().unwrap(), columns.next().unwrap());
            let bits = |one: &str| u32::from_str_radix(&form.replace('x', one), 2).unwrap();
            let kind = match kind {
                "integer" => Kind::Integer,
                "vector" => Kind::Vector,
                "absent" => Kind::Absent,
                other => panic!("知らない種類 {other}"),
            };
            Encoding { name, mask: !(bits("1") ^ bits("0")), bits: bits("0"), kind }
        })
        .collect()
}

/// CPU にはあるが、利用者のコード (EL0) では未定義になる形と、未定義と決まっている形 (UDF)。
const PRIVILEGED: [&str; 10] = [
    "DCPS1_DC_exception",
    "DCPS2_DC_exception",
    "DCPS3_DC_exception",
    "DRPS_64E_branch_reg",
    "ERET_64E_branch_reg",
    "HLT_EX_exception",
    "HVC_EX_exception",
    "MSR_SI_pstate",
    "SMC_EX_exception",
    "UDF_only_perm_undef",
];

/// 欄がシステムレジスタや操作の名前で、EL0 で使えるものがごく僅かな形。受け取る名前は oracle が確かめる。
const NAMED: [&str; 4] = ["MRS_RS_systemmove", "MSR_SR_systemmove", "SYSL_RC_systeminstrs", "SYS_CR_systeminstrs"];

/// SIMD のレジスタの読み書きの、足すレジスタの広げ方の番号が無い組か (表の条件ではなく、命令の擬似コードが拒む)。
const fn unknown_extension(word: u32) -> bool {
    word & 0x3F20_0C00 == 0x3C20_0800 && word >> 14 & 1 == 0
}

/// 浮動小数点と SIMD のデータ処理の群か。解読はこの群を分けずに `Vector` とする。
const fn vector_group(word: u32) -> bool {
    word >> 25 & 7 == 7
}

/// 形ごとに残りのビットを変えた語を作り、この CPU にある形だけを受け取ることを確かめる。欄の値による未定義は、
/// モデルの記録 (oracle) が確かめる。
#[test]
fn every_encoding_of_the_architecture_is_accepted_or_refused_as_listed() {
    let table = encodings();
    let of = |kind| table.iter().filter(|encoding| encoding.kind == kind).collect::<Vec<_>>();
    let (integer, vector) = (of(Kind::Integer), of(Kind::Vector));
    let mut numbers = Numbers::new(1);
    let mut wrong = Vec::new();
    for encoding in &table {
        let mut accepted = false;
        for _ in 0..60 {
            let free = u32::try_from(numbers.next() >> 32).unwrap() & !encoding.mask;
            let word = encoding.bits | free;
            let listed = |forms: &[&Encoding]| forms.iter().any(|form| form.matches(word));
            let answer = decode(word);
            let right = match answer {
                Ok(_) => listed(&integer),
                Err(Refusal::Vector) => vector_group(word) || listed(&vector),
                Err(Refusal::Undefined) => !listed(&vector) || unknown_extension(word),
            };
            if !right {
                wrong.push(format!("{word:08x} ({}) を {answer:?} と解読した", encoding.name));
                break;
            }
            accepted |= answer.is_ok();
        }
        // 後の機能の知らせ (BTI など) は、この CPU では何もしない命令として受け取る。
        let expected = encoding.kind == Kind::Integer && !PRIVILEGED.contains(&encoding.name);
        if accepted != expected && encoding.kind != Kind::Absent && !NAMED.contains(&encoding.name) {
            wrong.push(format!("{} を {} と解読した", encoding.name, if accepted { "受け取る" } else { "全て拒む" }));
        }
    }
    assert!(table.len() > 2000, "表が {} 行しか無い", table.len());
    assert!(wrong.is_empty(), "{} 件が違う:\n{}", wrong.len(), wrong[..wrong.len().min(60)].join("\n"));
}
