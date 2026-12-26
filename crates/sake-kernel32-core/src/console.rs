//! コンソールの状態: 制御の知らせの関数の並びと、入力と出力のコードページ。

#[cfg(kani)]
mod proofs;

use sake_save::Save;

/// 制御の知らせを受けるゲストの関数の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Handler(pub u32);

/// プロセスのコンソールの制御の知らせの状態。
#[derive(Debug, Default, Save)]
pub struct Console {
    /// 登録した関数 (登録の順)。
    #[save(1)]
    handlers: Vec<Handler>,
    /// `SetConsoleCtrlHandler(NULL, TRUE)` で立てた、Ctrl+C を無視する印。
    #[save(2)]
    ignore_ctrl_c: bool,
    /// プロセスに付いているコンソール。
    #[save(3)]
    attached: Option<ConsoleId>,
}

/// コンソールの番号 ([`Consoles`] の並びの位置)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
struct ConsoleId(usize);

/// 全てのプロセスの使うコンソール (作った順)。
#[derive(Debug, Default, Save)]
#[save(transparent)]
pub struct Consoles(Vec<ConsolePages>);

/// 一つのコンソールのコードページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ConsolePages {
    /// 入力のコードページ。
    #[save(1)]
    input: u32,
    /// 出力のコードページ。
    #[save(2)]
    output: u32,
}

/// コンソールの側。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 入力。
    Input,
    /// 出力。
    Output,
}

impl ConsolePages {
    /// 作ったばかりのコンソール。
    ///
    /// # 契約
    /// - 後: 入力も出力も、地域の設定 `region` の OEM コードページ @kani(console_pages) @test(sake::guests concode::the_default_host_matches_windows)
    const fn new(oem: u32) -> ConsolePages {
        ConsolePages { input: oem, output: oem }
    }

    /// `side` のコードページ。
    ///
    /// # 契約
    /// - 後: 最後に [`ConsolePages::set`] で置いた番号 @kani(console_pages)
    ///
    /// 篩型で絞らない: 欄を返すだけ
    #[must_use]
    pub const fn page(self, side: Side) -> u32 {
        match side {
            Side::Input => self.input,
            Side::Output => self.output,
        }
    }

    /// `side` のコードページを `page` にする。
    ///
    /// # 契約
    /// - 後: `side` だけが `page` になる @kani(console_pages) @test(sake::guests conpages::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, Side, u32))]
    pub const fn set(&mut self, side: Side, page: u32) {
        match side {
            Side::Input => self.input = page,
            Side::Output => self.output = page,
        }
    }
}

/// `IMAGE_SUBSYSTEM_WINDOWS_CUI`。
const CONSOLE_SUBSYSTEM: u16 = 3;

impl Console {
    /// 子のプロセスの始めの状態。
    ///
    /// # 契約
    /// - 後: 同じコンソールが付き、登録した関数は無い @test(sake::guests conshare::the_default_host_matches_windows)
    #[must_use]
    pub const fn inherited(&self) -> Console {
        Console { handlers: Vec::new(), ignore_ctrl_c: false, attached: self.attached }
    }

    /// サブシステム `subsystem` の実行ファイルのプロセスを始める。コンソールのサブシステムなら、受け継いだコンソールか、無ければ新しいコンソールを付ける。
    ///
    /// # 契約
    /// - 後: コンソールのサブシステム (3) のときだけ、コンソールが付いている。新しいコンソールは `consoles` に地域の設定 `region` で足す @test(sake::guests concode::the_default_host_matches_windows) @test(sake::guests nocon::the_default_host_matches_windows) @test(sake::guests conshare::the_default_host_matches_windows)
    /// - 変える: self, consoles
    ///
    /// 篩型で絞らない: サブシステムはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, u16, &mut Consoles, u32))]
    pub fn begin(&mut self, subsystem: u16, consoles: &mut Consoles, oem: u32) {
        self.attached = match (subsystem, self.attached) {
            (CONSOLE_SUBSYSTEM, Some(shared)) => Some(shared),
            (CONSOLE_SUBSYSTEM, None) => {
                consoles.0.push(ConsolePages::new(oem));
                consoles.0.len().checked_sub(1).map(ConsoleId)
            }
            (_, _) => None,
        };
    }

    /// 関数を登録するか外す。外せたか (登録はいつも成功)。
    ///
    /// # 契約
    /// - 後: `add` なら `handler` を並びの最後に足して true。外すなら、並びの最後から探した同じ関数を一つ除いて true、無ければ並びを変えずに false @test(sake::guests signal::the_default_host_matches_windows)
    /// - 変える: self
    pub fn set(&mut self, handler: Handler, add: bool) -> bool {
        if add {
            self.handlers.push(handler);
            return true;
        }
        match self.handlers.iter().rposition(|&registered| registered == handler) {
            Some(index) => {
                self.handlers.remove(index);
                true
            }
            None => false,
        }
    }

    /// Ctrl+C を無視する印を置く。
    ///
    /// # 契約
    /// - 後: 印は `ignore` で、登録した関数は変わらない @test(sake::guests signal::the_default_host_matches_windows)
    /// - 変える: self.ignore_ctrl_c
    pub const fn ignore_ctrl_c(&mut self, ignore: bool) {
        self.ignore_ctrl_c = ignore;
    }

    /// `consoles` の中の、このプロセスのコンソールのコードページ。
    ///
    /// # 契約
    /// - 後: コンソールを持たなければ `None`、他は [`Console::begin`] で開いたか継いだコンソールの組 @test(children_share_their_parents_pages)
    ///
    /// 篩型で絞らない: 並びはどの長さでも (引くだけ)
    pub fn pages<'c>(&self, consoles: &'c mut Consoles) -> Option<&'c mut ConsolePages> {
        let ConsoleId(at) = self.attached?;
        consoles.0.get_mut(at)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Console, Consoles, Handler, Side};

    proptest! {
        /// コンソールのプログラムの子は親のコンソールを使い、変えたコードページは互いに見える。親がコンソールを持たなければ新しい
        /// コンソールで、親から見えない。GUI の子はコンソールを持たない。
        #[test]
        fn children_share_their_parents_pages(parent in any::<u16>(), child in any::<u16>(), oem in any::<u32>(), page in any::<u32>()) {
            let mut consoles = Consoles::default();
            let mut first = Console::default();
            first.begin(parent, &mut consoles, oem);
            prop_assert_eq!(first.pages(&mut consoles).map(|pages| (pages.page(Side::Input), pages.page(Side::Output))), (parent == 3).then_some((oem, oem)));
            let mut second = first.inherited();
            second.begin(child, &mut consoles, oem);
            if let Some(pages) = second.pages(&mut consoles) {
                pages.set(Side::Output, page);
            }
            prop_assert_eq!(second.pages(&mut consoles).map(|pages| pages.page(Side::Output)), (child == 3).then_some(page));
            prop_assert_eq!(first.pages(&mut consoles).map(|pages| pages.page(Side::Output)), (parent == 3).then_some(if child == 3 { page } else { oem }));
        }

        /// 登録した関数は、後のものから一つずつ外れ、登録した数より多くは外れない。
        #[test]
        fn handlers_leave_one_at_a_time(handlers in proptest::collection::vec(0u32..3, 0..12), wanted in 0u32..3) {
            let mut console = Console::default();
            for handler in &handlers {
                prop_assert!(console.set(Handler(*handler), true));
            }
            for _ in handlers.iter().filter(|handler| **handler == wanted) {
                prop_assert!(console.set(Handler(wanted), false));
            }
            prop_assert!(!console.set(Handler(wanted), false));
        }
    }
}
