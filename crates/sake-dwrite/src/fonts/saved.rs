//! 書体と家族の行の、状態の保存の形。

use sake_save::{Input, LoadError, Save, Writer};
use super::{FontRow, FamilyRow, LISTS};

/// 同じ家族を持つ初めの並びの番号と、家族の初めの名前で書く。並びに家族を足しても、前の保存は同じ家族を指す。
impl Save for &'static FamilyRow {
    fn save(&self, out: &mut Writer) {
        let list = LISTS.iter().find(|(_, rows)| rows.contains(self)).map(|(number, _)| *number);
        (list, self.names.first().map(|(_, name)| String::from(*name))).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static FamilyRow, LoadError> {
        let (list, name) = <(Option<u32>, Option<String>)>::load(input)?;
        let (_, rows) = LISTS.iter().find(|(number, _)| Some(*number) == list).ok_or(LoadError::Newer)?;
        rows.iter().find(|row| row.names.first().map(|(_, name)| *name) == name.as_deref()).ok_or(LoadError::Newer)
    }
}

/// 書体の行の、保存に書く見分け。行の番号は表を作り直すと変わるので、名前と実体で引き直す。
#[derive(Debug, PartialEq, Eq, Save)]
struct Named {
    /// 書体の家族。
    #[save(1)]
    family: &'static FamilyRow,
    /// 書体の初めの名前。
    #[save(2)]
    name: Option<String>,
    /// 模倣 (DWRITE_FONT_SIMULATIONS)。
    #[save(3)]
    simulations: u32,
    /// ファイルの道筋。
    #[save(4)]
    path: String,
    /// ファイルの中の実体の番号。
    #[save(5)]
    index: u32,
}

/// 書体の行 `row` は家族 `family` の `named` か。
///
/// # 契約
/// - 後: 家族と名前と実体の見分けが全て同じなら真 @test(every_font_comes_back_from_a_save)
fn named(family: &'static FamilyRow, row: &FontRow) -> Named {
    Named { family, name: row.names.first().map(|(_, name)| String::from(*name)), simulations: row.simulations, path: String::from(row.path), index: row.index }
}

/// 行を持つ初めの家族と、その中での見分けで書く。
impl Save for &'static FontRow {
    fn save(&self, out: &mut Writer) {
        let family = LISTS.iter().flat_map(|(_, families)| families.iter()).find(|family| family.fonts.contains(self));
        family.map(|family| named(family, self)).save(out);
    }

    fn load(input: Input<'_>) -> Result<&'static FontRow, LoadError> {
        let wanted = <Option<Named>>::load(input)?.ok_or(LoadError::Newer)?;
        let family = wanted.family;
        family.fonts.iter().find(|row| named(family, row) == wanted).copied().ok_or(LoadError::Newer)
    }
}
