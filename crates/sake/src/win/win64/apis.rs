//! 幅を変えて呼べることを確かめた関数の表 (`apis.tsv`)。
//!
//! 引数と答えの形は型の表 ([`sake_win64::types`]) にあるが、型からは決まらないこと (失敗したときに出力の構造体を書くか、幅で変わる振る舞いが無いか) は関数ごとに確かめる。表に無い関数は、32 ビットの実装があっても呼ばない。

use sake_num::{Absent, OrAbsent as _};
use sake_win64::call::Written;
use sake_win64::listing;
use sake_win64::types::Function;

use crate::win::leaf::by_row;

/// 表。列は DLL、名前、出力の構造体を書いたと分かる答え、32 ビットの関数が x64 の形のまま扱う
/// 引数 (x64 のコードの番地か、x64 の形で読み書きする構造体の番地)。
const TABLE: &str = include_str!("apis.tsv");

/// 両方の幅の行へ移した関数の、表にあった行。前のビルドの保存は、この形の呼び出しの途中や入口を持つので、開くときだけ引く (新しい呼び出しの
/// 入口はここから作らない)。
const RETIRED: &str = include_str!("retired.tsv");

/// 番地の幅の値を受け取るか返すので、x64 からは 64 ビットの値を扱う別の関数 (sake の口) を呼ぶ関数。DLL と名前、口の名前。
const WIDER: [(&str, &str, &str); 3] = [("kernel32", "FlsGetValue", "FlsLoad"), ("kernel32", "FlsGetValue2", "FlsPeek"), ("kernel32", "FlsSetValue", "FlsStore")];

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
}

/// 表の一行。
///
/// # 契約
/// - 拒む: [`listing::row`] が拒む行なら `None` @test(every_row_is_whole)
/// - 後: その行の関数 @test(every_row_is_whole)
///
/// 篩型で絞らない: 行はどの文字列でも (形が違えば拒む)
fn row(line: &'static str) -> Option<Wide> {
    let listing::Row { module, name, function, written } = listing::row(line)?;
    Some(Wide { module, name, function, written })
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
        let module = module.strip_suffix(".dll").absent(Absent::NotFound, &module);
        let (module, name) = WIDER.iter().find(|(owner, known, _)| *owner == module && *known == name).map(|(_, _, wider)| ("sake", *wider)).absent(Absent::NotFound, (module, name));
        let wanted = format!("{module}\t{name}\t");
        TABLE.lines().find(|line| line.starts_with(&wanted)).and_then(row)
    }

    /// 保存にある DLL `module` の関数 `name`。表にあるか、前に表にあった関数。
    ///
    /// # 契約
    /// - 拒む: どちらにも無ければ `None` @test(sake::saves saves_of_earlier_builds_go_on_in_this_build)
    /// - 後: その行の関数 @test(sake::saves saves_of_earlier_builds_go_on_in_this_build)
    ///
    /// 篩型で絞らない: 名前はどれでも (表と比べるだけ)
    fn revive(module: &str, name: &str) -> Option<Wide> {
        let wanted = format!("{module}\t{name}\t");
        Wide::find(module, name).or_else(|| RETIRED.lines().find(|line| line.starts_with(&wanted)).and_then(row))
    }
}

by_row!(Wide, Wide::revive);

#[cfg(test)]
mod tests {
    use sake_win64::types::{Direction, Kind, Value};

    use super::*;

    /// 手書きの表は減る一方にする。新しい関数は表に足さず、両方の幅の行 (`api!(Dll, "名前", portable 処理)`) で書く。行を移すときは
    /// `retired.tsv` へ行ごと動かして、表の行の数の上限を下げる (二つの表の行の合計は変わらない)。
    #[test]
    fn the_table_only_shrinks() {
        assert_eq!(TABLE.lines().count(), 100, "apis.tsv の行の数が変わった。足さずに両方の幅の行で書く。減らしたなら上限も下げる");
        assert_eq!(TABLE.lines().count() + RETIRED.lines().count(), 551, "移した行は retired.tsv へ動かす。どちらの表にも新しい行は足さない");
        for line in RETIRED.lines() {
            let wide = row(line).unwrap_or_else(|| panic!("{line}"));
            assert_eq!(Wide::find(wide.module, wide.name), None, "{line}: 表にも残っている");
            assert_eq!(sake_save::read(&sake_save::write(&wide)).as_ref(), Ok(&wide), "{line}: 保存");
        }
    }

    /// どの行も (32 ビットの実装があることは、葉の DLL も持つ sake-windows の試験が見る)、写せる引数と答えだけを持ち、出力の構造体があるときだけ書いたと分かる答えを決めている。行は名前の順。
    #[test]
    fn every_row_is_whole() {
        let lines: Vec<&str> = TABLE.lines().collect();
        assert!(lines.is_sorted());
        for line in lines {
            let wide = row(line).unwrap_or_else(|| panic!("{line}"));
            assert!(wide.function.answer.is_none() || sake_win64::call::answer(wide.function.answer, sake_win64::call::Returned { eax: 0, edx: 0 }).is_some(), "{line}: 写せない答え");
            assert_eq!(sake_save::read(&sake_save::write(&wide)).as_ref(), Ok(&wide), "{line}: 保存");
            let mut writes = false;
            for (at, param) in wide.function.params.iter().enumerate() {
                match param {
                    Value::Pointed(to) => writes |= to.direction != Direction::Read,
                    Value::Plain(kind) => assert!(!matches!(kind, Kind::Function | Kind::Interface | Kind::Union | Kind::Struct(_) | Kind::To(_)), "{line}: 写せない引数 {at}"),
                    Value::Word | Value::Single | Value::Double => {}
                }
            }
            assert_eq!(writes, wide.written != Written::Nothing, "{line}: 出力の構造体");
        }
    }
}
