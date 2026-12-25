//! 幅を変えて呼べることを確かめた関数の表 (`apis.tsv`)。
//!
//! 引数と答えの形は型の表 ([`sake_win64::types`]) にあるが、型からは決まらないこと (失敗したときに出力の構造体を書くか、戻った後も
//! 構造体を使うか、幅で変わる振る舞いが無いか) は関数ごとに確かめる。表に無い関数は、32 ビットの実装があっても呼ばない。

use sake_save::{Input, LoadError, Save, Writer};
use sake_win64::types::{self, Function, Kind, Value};

/// 表。列は DLL、名前、出力の構造体を書いたと分かる答え、戻った後も使われるので 0 だけを受け取る引数、32 ビットの関数が x64 の形のまま扱う
/// 引数 (x64 のコードの番地か、x64 の形で読み書きする構造体の番地)。
const TABLE: &str = include_str!("apis.tsv");

/// 番地の幅の値を受け取るか返すので、x64 からは 64 ビットの値を扱う別の関数 (sake の口) を呼ぶ関数。DLL と名前、口の名前。
const WIDER: [(&str, &str, &str); 2] = [("kernel32", "FlsGetValue", "FlsLoad"), ("kernel32", "FlsSetValue", "FlsStore")];

/// 出力の構造体を書いたと分かる答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Written {
    /// 出力の構造体は無い。
    Nothing,
    /// いつも書く。
    Always,
    /// 答えが 0 でないとき。
    NonZero,
    /// 答えが 0 のとき。
    Zero,
}

/// x64 から呼べる関数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::win) struct Wide {
    /// DLL (小文字、拡張子なし)。
    pub(super) module: &'static str,
    /// 名前。
    pub(super) name: &'static str,
    /// 引数と答えの形。x64 の形のまま渡す引数は、ただの番地にしてある。
    pub(super) function: Function,
    /// 出力の構造体を書いたと分かる答え。
    pub(super) written: Written,
    /// 0 だけを受け取る引数。
    pub(super) kept: Vec<usize>,
}

/// 引数の番号の並び `text` (`-` は無し)。
///
/// # 契約
/// - 拒む: 数でない番号があれば `None` @test(every_row_is_whole)
/// - 後: 番号 @test(every_row_is_whole)
///
/// 篩型で絞らない: 行はどの文字列でも (形が違えば拒む)
fn listed(text: &str) -> Option<Vec<usize>> {
    if text == "-" { Some(Vec::new()) } else { text.split(',').map(|at| at.parse().ok()).collect() }
}

/// 表の一行。
///
/// # 契約
/// - 拒む: 列の足りない行か、型の表に無い関数なら `None` @test(every_row_is_whole)
/// - 後: その行の関数 @test(every_row_is_whole)
///
/// 篩型で絞らない: 行はどの文字列でも (形が違えば拒む)
fn row(line: &'static str) -> Option<Wide> {
    let mut columns = line.split('\t');
    let (module, name) = (columns.next()?, columns.next()?);
    let written = match columns.next()? {
        "-" => Written::Nothing,
        "always" => Written::Always,
        "nonzero" => Written::NonZero,
        "zero" => Written::Zero,
        _ => return None,
    };
    let kept = listed(columns.next()?)?;
    let mut function = types::function(module, name)?;
    for at in listed(columns.next()?)? {
        *function.params.get_mut(at)? = Value::Plain(Kind::Pointer);
    }
    Some(Wide { module, name, function, written, kept })
}

impl Wide {
    /// DLL `module` の関数 `name`。
    ///
    /// # 契約
    /// - 拒む: 表に無ければ `None` @test(sake::win64 what_is_not_listed_is_named)
    /// - 後: 表の行の関数。64 ビットの値を扱う口があればその口 @test(sake::win64 every_listed_function_is_called) @test(sake::guests x64fls::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどれでも (表と比べるだけ)
    pub(super) fn find(module: &str, name: &str) -> Option<Wide> {
        let module = module.to_ascii_lowercase();
        let module = module.strip_suffix(".dll").unwrap_or(&module);
        let (module, name) = WIDER.iter().find(|(owner, known, _)| *owner == module && *known == name).map_or((module, name), |(_, _, wider)| ("sake", *wider));
        let wanted = format!("{module}\t{name}\t");
        TABLE.lines().find(|line| line.starts_with(&wanted)).and_then(row)
    }
}

/// DLL と名前で書く。形と約束は、読む側の表から引き直す。
impl Save for Wide {
    fn save(&self, out: &mut Writer) {
        (String::from(self.module), String::from(self.name)).save(out);
    }

    fn load(input: Input<'_>) -> Result<Wide, LoadError> {
        let (module, name) = <(String, String)>::load(input)?;
        Wide::find(&module, &name).ok_or(LoadError::Newer)
    }
}

#[cfg(test)]
mod tests {
    use sake_win64::types::Direction;

    use super::*;
    use crate::pe::Symbol;
    use crate::win::api::Dll;
    use crate::win::leaf::Shelf;

    /// どの行も、32 ビットの実装のある関数 (葉の DLL の分は sake-windows の試験が見る) で、写せる引数と答えだけを持ち、出力の構造体があるときだけ書いたと分かる答えを決めている。行は名前の順。
    #[test]
    fn every_row_is_whole() {
        let lines: Vec<&str> = TABLE.lines().collect();
        assert!(lines.is_sorted());
        for line in lines {
            let wide = row(line).unwrap_or_else(|| panic!("{line}"));
            let symbol = Symbol::Name(wide.name.to_owned());
            assert!(crate::win::userland::in_guest(wide.module, &symbol) || Dll::named(wide.module).is_some_and(|dll| dll.within().is_none() || Shelf::BASE.find_symbol(dll, &symbol).is_some()), "{line}: 32 ビットの実装が無い");
            assert!(wide.function.answer.is_none() || sake_win64::call::answer(wide.function.answer, 0, 0).is_some(), "{line}: 写せない答え");
            assert_eq!(sake_save::read(&sake_save::write(&wide)).as_ref(), Ok(&wide), "{line}: 保存");
            let mut writes = false;
            for (at, param) in wide.function.params.iter().enumerate() {
                if wide.kept.contains(&at) {
                    assert!(matches!(param, Value::Pointed(_)), "{line}: 形の変わらない引数 {at} は断らなくてよい");
                    continue;
                }
                match param {
                    Value::Pointed(to) => writes |= to.direction != Direction::Read,
                    Value::Plain(kind) => assert!(!matches!(kind, Kind::Function | Kind::Interface | Kind::Union | Kind::Struct(_) | Kind::To(_)), "{line}: 写せない引数 {at}"),
                    Value::Word | Value::Single | Value::Double => {}
                }
            }
            assert_eq!(writes, wide.written != Written::Nothing, "{line}: 出力の構造体");
            assert!(wide.kept.iter().all(|at| *at < wide.function.params.len()), "{line}: 無い引数");
        }
        for broken in ["", "kernel32", "kernel32\tWriteFile\tsometimes\t-\t-", "kernel32\tWriteFile\t-\tx\t-", "kernel32\tWriteFile\t-\t4", "kernel32\tWriteFile\t-\t4\t5", "kernel32\tNoSuchFunction\t-\t-\t-"] {
            assert_eq!(row(broken), None, "{broken}");
        }
    }
}
