//! `setlocale` の持つ地域。C の地域は二つの名前 (`C` と `POSIX`) で呼べ、呼んだ名前を分類ごとに覚える。

use sake_num::{Absent, OrAbsent as _};

/// C の地域の名前。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Name {
    /// `C`
    #[default]
    C,
    /// `POSIX`
    Posix,
}

impl Name {
    /// `text` の名前。C の地域の名前でなければ `None`。
    ///
    /// # 契約
    /// - 後: [`Name::text`] の逆 @test(categories_keep_their_own_name)
    #[must_use]
    pub fn read(text: &[u8]) -> Option<Name> {
        [Name::C, Name::Posix].into_iter().find(|name| name.text() == text)
    }

    /// 名前の文字。
    ///
    /// # 契約
    /// - 後: `C` か `POSIX` @test(categories_keep_their_own_name)
    #[must_use]
    pub const fn text(self) -> &'static [u8] {
        match self {
            Name::C => b"C",
            Name::Posix => b"POSIX",
        }
    }
}

/// 全部でない、一つの分類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// `LC_COLLATE`
    Collate,
    /// `LC_CTYPE`
    Ctype,
    /// `LC_MONETARY`
    Monetary,
    /// `LC_NUMERIC`
    Numeric,
    /// `LC_TIME`
    Time,
    /// `LC_MESSAGES`
    Messages,
}

impl Part {
    /// `<locale.h>` の番号。
    ///
    /// # 契約
    /// - 後: 1 から 6 @test(categories_keep_their_own_name)
    #[must_use]
    pub const fn number(self) -> i32 {
        match self {
            Part::Collate => 1,
            Part::Ctype => 2,
            Part::Monetary => 3,
            Part::Numeric => 4,
            Part::Time => 5,
            Part::Messages => 6,
        }
    }

    /// 六つの分類。番号の順。
    pub const ALL: [Part; 6] = [Part::Collate, Part::Ctype, Part::Monetary, Part::Numeric, Part::Time, Part::Messages];

    /// 空の名前で選ぶときに見る環境変数。前のものが先。
    ///
    /// # 契約
    /// - 後: `LC_ALL`、分類の名前、`LANG` の順 @test(categories_keep_their_own_name)
    #[must_use]
    pub const fn variables(self) -> [&'static [u8]; 3] {
        let own: &'static [u8] = match self {
            Part::Collate => b"LC_COLLATE",
            Part::Ctype => b"LC_CTYPE",
            Part::Monetary => b"LC_MONETARY",
            Part::Numeric => b"LC_NUMERIC",
            Part::Time => b"LC_TIME",
            Part::Messages => b"LC_MESSAGES",
        };
        [b"LC_ALL", own, b"LANG"]
    }
}

/// `setlocale` の分類の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// `LC_ALL`
    All,
    /// 一つの分類。
    One(Part),
}

impl Category {
    /// 番号 `number` の分類。
    ///
    /// # 契約
    /// - 後: 0 から 6 だけがある @test(categories_keep_their_own_name)
    #[must_use]
    pub fn from_number(number: i32) -> Option<Category> {
        if number == 0 {
            return Some(Category::All);
        }
        Part::ALL.into_iter().find(|part| part.number() == number).map(Category::One)
    }

    /// この分類の指す、一つ一つの分類。
    ///
    /// # 契約
    /// - 後: 全部なら六つを番号の順に、他はその一つ @test(categories_keep_their_own_name)
    #[must_use]
    pub const fn parts(self) -> &'static [Part] {
        match self {
            Category::All => &Part::ALL,
            Category::One(Part::Collate) => &[Part::Collate],
            Category::One(Part::Ctype) => &[Part::Ctype],
            Category::One(Part::Monetary) => &[Part::Monetary],
            Category::One(Part::Numeric) => &[Part::Numeric],
            Category::One(Part::Time) => &[Part::Time],
            Category::One(Part::Messages) => &[Part::Messages],
        }
    }
}

/// 分類ごとの名前。始めはどれも `C`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Locale {
    names: [Name; 6],
}

impl Locale {
    fn of(self, part: Part) -> Name {
        Part::ALL.iter().zip(self.names).find(|(known, _)| **known == part).map(|(_, name)| name).absent(Absent::NotFound, Name::C)
    }

    /// `part` の名前を `name` にする。
    ///
    /// # 契約
    /// - 後: 他の分類は変えない @test(categories_keep_their_own_name)
    pub fn set(&mut self, part: Part, name: Name) {
        for (known, kept) in Part::ALL.iter().zip(&mut self.names) {
            if *known == part {
                *kept = name;
            }
        }
    }

    /// `setlocale` が返す文字。全部の分類の名前が違えば、`/` で番号の順に繋ぐ。
    ///
    /// # 契約
    /// - 後: macOS の形 @test(categories_keep_their_own_name)
    #[must_use]
    pub fn named(self, category: Category) -> Vec<u8> {
        let mut names: Vec<&[u8]> = category.parts().iter().map(|part| self.of(*part).text()).collect();
        if names.windows(2).all(|pair| pair.first() == pair.last()) {
            names.truncate(1);
        }
        names.join(&b'/')
    }
}

#[cfg(test)]
mod tests;
