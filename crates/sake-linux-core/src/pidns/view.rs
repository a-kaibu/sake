//! ゲストの渡す番号と、ゲストへ出す番号。読む側の名前空間を通して行き来する。

use super::Made;

/// ゲストの渡した番号。読む側の名前空間で訳すまで、どのスレッドも指さない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Named(u32);

impl Named {
    /// ゲストの渡した値 `number`。
    #[must_use]
    pub const fn new(number: u32) -> Named {
        Named(number)
    }
}

/// ゲストへ出す番号。読む側の名前空間に居ないものは 0。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown(u32);

impl Shown {
    /// 始めの名前空間の読み手の見る番号 (試験の原因を作る)。
    #[cfg(test)]
    pub(crate) const fn initial(global: u32) -> Shown {
        Shown(global)
    }

    /// ゲストのメモリと戻り値に書く値。
    #[must_use]
    pub const fn number(self) -> u32 {
        self.0
    }
}

/// ある名前空間から見た番号。始めの名前空間は番号をそのまま見る。
#[derive(Clone, Copy, Debug)]
pub struct View<'a>(pub(super) Option<&'a Made>);

impl View<'static> {
    /// 始めの名前空間。
    pub const INITIAL: View<'static> = View(None);
}

impl View<'_> {
    /// 始めの名前空間の番号 `global` の、この名前空間での番号。
    ///
    /// # 契約
    /// - 後: 始めの名前空間からはそのまま、作った名前空間からは中で生まれたものだけが見える @test(sake-linux-core pidns::tests::numbers_are_counted_in_every_ancestor)
    #[must_use]
    pub fn shown(self, global: u32) -> Shown {
        match self.0 {
            Some(made) => match made.seen.get(&global) {
                Some(&local) => Shown(local),
                None => Shown(0),
            },
            None => Shown(global),
        }
    }

    /// ゲストの渡した番号 `named` の指すものの、始めの名前空間の番号。居なければ `None`。
    #[must_use]
    pub fn global(self, Named(local): Named) -> Option<u32> {
        match self.0 {
            Some(made) => made.held.get(&local).copied(),
            None => Some(local),
        }
    }

    /// 0 と負が番号でない意味を持つ引数の訳。正は [`View::global`]、他はそのまま。
    #[must_use]
    pub fn global_or_special(self, named @ Named(local): Named) -> Option<u32> {
        if local.cast_signed() <= 0 { Some(local) } else { self.global(named) }
    }

    /// `global` のスレッドが見えるか。
    #[must_use]
    pub fn sees(self, global: u32) -> bool {
        self.0.is_none_or(|made| made.seen.contains_key(&global))
    }
}
