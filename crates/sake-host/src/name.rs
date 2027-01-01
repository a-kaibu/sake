//! ホストのファイルの名前と、大文字と小文字をそろえた名前。

use super::*;

/// 記憶域の根からの道筋。名前の大文字と小文字を区別しない照合は、記憶域の実装が行う。
///
/// 名前は WTF-8 ([`Wtf8`]): W 版の関数の名前の対になっていないサロゲートも損なわずに記憶域へ渡す (Windows の
/// NTFS は名前を UTF-16 の単位の並びのまま持つ。guest/lonename.golden)。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct HostPath(Parts);

/// 道筋の名前の列。よくある深さの道筋は置き場を確保しない。
pub type Parts = smallvec::SmallVec<[Wtf8; 3]>;

impl HostPath {
    /// 区切った名前の列から作る。
    ///
    /// # 契約
    /// - 後: 区切った名前の列そのままの道筋 @test(folding_ignores_case_like_windows)
    #[must_use]
    pub fn new(parts: Vec<Wtf8>) -> HostPath {
        HostPath(Parts::from_vec(parts))
    }

    /// 置き場を確保せずに組んだ名前の列から作る。
    ///
    /// # 契約
    /// - 後: 区切った名前の列そのままの道筋 @test(folding_ignores_case_like_windows)
    #[must_use]
    pub const fn of(parts: Parts) -> HostPath {
        HostPath(parts)
    }

    /// 名前の列。
    ///
    /// # 契約
    /// - 後: 作ったときの名前の列 @test(folding_ignores_case_like_windows)
    #[must_use]
    pub fn parts(&self) -> &[Wtf8] {
        &self.0
    }

    /// このディレクトリの中の、名前 `name` の道筋。
    ///
    /// # 契約
    /// - 後: 名前の列の終わりに `name` を足したもの @test(a_child_lies_in_its_directory)
    #[must_use]
    pub fn child(&self, name: Wtf8) -> HostPath {
        let mut parts = self.0.clone();
        parts.push(name);
        HostPath(parts)
    }

    /// 大文字と小文字の違いを除いた形 (同じファイルかどうかの照合に使う)。
    ///
    /// # 契約
    /// - 後: 各々の名前の文字を `fold_name` で畳んだ道筋 (冪等) @test(folding_ignores_case_like_windows)
    #[must_use]
    pub fn folded(&self) -> FoldedPath {
        FoldedPath(self.0.iter().map(fold_name).collect())
    }
}

/// 大文字と小文字の違いを除いた道筋。同じファイルかどうかの照合と、道筋ごとの表の鍵に使う。[`HostPath::folded`] だけが
/// 作るので、畳んでいない道筋で開いているファイルを照合する誤り (共有の衝突を見落とす) は型で書けない。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct FoldedPath(Parts);

impl FoldedPath {
    /// 畳んだ道筋を取り出す (道筋を自分で組み立てて鍵にする記憶域の表に使う)。
    ///
    /// # 契約
    /// - 後: 各々の名前を畳んだ道筋 @test(folding_ignores_case_like_windows)
    #[must_use]
    pub fn into_path(self) -> HostPath {
        HostPath(self.0)
    }

    /// 畳んだ名前の列。
    ///
    /// # 契約
    /// - 後: 根からの、畳んだ名前の列 @test(folding_ignores_case_like_windows)
    #[must_use]
    pub fn parts(&self) -> &[Wtf8] {
        &self.0
    }

    /// 直ぐ上のディレクトリ。
    ///
    /// # 契約
    /// - 拒む: 根なら `None`
    /// - 後: 終わりの名前を除いた道筋 @test(folding_ignores_case_like_windows)
    #[must_use]
    pub fn parent(&self) -> Option<FoldedPath> {
        self.parts().split_last().map(|(_, parent)| FoldedPath(parent.iter().cloned().collect()))
    }

    /// `from` の下 (`from` 自身を含む) の道筋なら、`from` を `to` に付け替えた道筋。
    ///
    /// # 契約
    /// - 拒む: `from` で始まらなければ `None`
    /// - 後: `to` に `from` の後の残りの名前を付けた道筋 @test(open_files_follow_the_model)
    #[must_use]
    pub fn rebased(&self, from: &FoldedPath, to: &FoldedPath) -> Option<FoldedPath> {
        let rest = self.parts().strip_prefix(from.parts())?;
        Some(FoldedPath(to.parts().iter().chain(rest).cloned().collect()))
    }
}

/// 名前の大文字と小文字の違いを除いた形。
///
/// Windows (NTFS) は名前の UTF-16 の単位を一つずつ大文字の表で写して照合する。表は LCMAP_UPPERCASE と同じ (guest/casemap.golden から作った写し)。Unicode の大文字・小文字の
/// 決まりとは違う: ケルビン記号と k、Ω 記号と ω、ẞ と ß、ǅ と Ǆ、補助面の文字は Windows では別の名前
/// (guest/namecase.golden)。全角の英字・ギリシャ文字・キリル文字・ローマ数字は同じ名前 (guest/sjispath.ja-golden)。
/// 表はサロゲートを写さずサロゲートへも写さないので、対になったサロゲートは対のまま、対になっていないものはそのまま。
///
/// # 契約
/// - 後: 各々の UTF-16 の単位を `fold_unit` で写した名前 (冪等) @test(folding_follows_the_measured_upper_table) @test(sake::guests namecase::the_default_host_matches_windows)
#[must_use]
pub fn fold_name(name: &Wtf8) -> Wtf8 {
    name.map_units(fold_unit)
}

/// 一つの符号点を名前の照合の大文字の表で写す。基本多言語面の文字と対になっていないサロゲートは一単位なので表で写し
/// (表はサロゲートを写さない: 試験 the_upper_table_keeps_surrogates_apart)、補助面の文字はそのまま。
///
/// # 契約
/// - 後: 一単位の符号点は測った大文字の表で写した符号点、補助面の文字はそのまま @test(folding_follows_the_measured_upper_table)
#[must_use]
pub fn fold_code_point(code: CodePoint) -> CodePoint {
    // 表はサロゲートを写さずサロゲートへも写さないので、写した単位が文字でなければ対になっていないサロゲート。
    let folded = |unit: u16| {
        let unit = fold_unit(unit);
        match char::from_u32(u32::from(unit)) {
            Some(c) => CodePoint::Char(c),
            None => CodePoint::Lone(unit),
        }
    };
    match code {
        CodePoint::Char(c) => match u16::try_from(c) {
            Ok(unit) => folded(unit),
            Err(_) => code,
        },
        CodePoint::Lone(unit) => folded(unit),
    }
}

/// UTF-16 の単位一つを名前の照合の大文字の表で写す (`fold_name` の一単位。Node のホストが JavaScript の名前を
/// 同じ表で畳むのに使う)。
///
/// # 契約
/// - 後: 測った大文字の表で写した単位 @test(folding_follows_the_measured_upper_table)
#[must_use]
pub fn fold_unit(unit: u16) -> u16 {
    sake_kernel32_core::ctype::upper(unit)
}
