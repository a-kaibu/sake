//! 登録したクラスの表に聞くこと: メッセージを受ける実装、クラスの関係と大きさと名前、受けるもののないときの一行。

use sake_num::{Absent, OrAbsent as _};

use super::Runtime;

/// 下のクラスかどうかを聞く、上のクラスの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ancestor(pub u64);

/// 受け手に無いセレクタの送信。
#[derive(Clone, Copy, Debug)]
pub struct Unrecognized<'a> {
    /// 送ったプロセスの番号。
    pub process: u32,
    /// 受け手の `isa`。
    pub isa: u64,
    /// 受け手。
    pub receiver: u64,
    /// セレクタの名前。
    pub selector: &'a [u8],
}

impl Runtime {
    /// `isa` (クラスかメタクラスの番地) を持つものが `selector` を受けるときの実装。受けるものが無ければ `None`。
    ///
    /// # 契約
    /// - 後: 自分から上へ辿って最初のメソッド。クラスへ送ったものは、クラスメソッドを根まで探し、無ければ根のインスタンスメソッド @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn lookup(&self, isa: u64, selector: &[u8]) -> Option<u64> {
        match self.metas.get(&isa) {
            Some(class) => self.shared(*class, selector),
            None => self.own(isa, selector),
        }
    }

    /// `super` へ送る: `current` (そのメソッドを定めたクラスかメタクラス) の上から探す。
    ///
    /// # 契約
    /// - 後: 上のクラスへ送ったのと同じ実装。根のメタクラスの上は根のクラス @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn lookup_super(&self, current: u64, selector: &[u8]) -> Option<u64> {
        if let Some(class) = self.metas.get(&current) {
            match self.classes.get(class)?.superclass {
                Some(superclass) => self.shared(superclass, selector),
                None => self.own(*class, selector),
            }
        } else {
            self.own(self.classes.get(&current)?.superclass?, selector)
        }
    }

    /// クラス `isa` のオブジェクトの中の、`name` のインスタンス変数の位置。自分から上へ辿って最初のもの。
    ///
    /// # 契約
    /// - 後: 上のクラスと重ならない位置 @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn ivar(&self, isa: u64, name: &[u8]) -> Option<u32> {
        let mut next = Some(isa);
        while let Some(at) = next {
            let class = self.classes.get(&at)?;
            if let Some((offset, _)) = class.ivars.get(name) {
                return Some(*offset);
            }
            next = class.superclass;
        }
        None
    }

    /// 名前が `name` のクラスの番地。
    ///
    /// # 契約
    /// - 後: 登録した名前のクラス @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn named(&self, name: &[u8]) -> Option<u64> {
        for (at, class) in &self.classes {
            if class.name == name {
                return Some(*at);
            }
        }
        None
    }

    /// クラス `from` から上の、インスタンスメソッド。
    fn own(&self, from: u64, selector: &[u8]) -> Option<u64> {
        let mut next = Some(from);
        while let Some(at) = next {
            let class = self.classes.get(&at)?;
            if let Some(imp) = class.methods.get(selector) {
                return Some(*imp);
            }
            next = class.superclass;
        }
        None
    }

    /// クラス `from` から上の、クラスメソッド。根まで無ければ、根のインスタンスメソッド。
    fn shared(&self, from: u64, selector: &[u8]) -> Option<u64> {
        let mut at = from;
        loop {
            let class = self.classes.get(&at)?;
            if let Some(imp) = class.class_methods.get(selector) {
                return Some(*imp);
            }
            match class.superclass {
                Some(superclass) => at = superclass,
                None => return self.own(at, selector),
            }
        }
    }

    /// `isa` を持つものの、`[x class]` の答え (クラスへ送ったものは自分自身)。
    ///
    /// # 契約
    /// - 後: 登録したクラスの番地 @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn class_of(&self, isa: u64) -> Option<u64> {
        self.metas.get(&isa).copied().or_else(|| self.classes.contains_key(&isa).then_some(isa))
    }

    /// クラス `class` の isa (メタクラス) 。
    ///
    /// # 契約
    /// - 後: 登録したメタクラスの番地 @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn meta(&self, class: u64) -> Option<u64> {
        self.classes.get(&class).map(|class| class.meta)
    }

    /// `at` が登録したクラスの番地か (メタクラスは違う)。
    ///
    /// # 契約
    /// - 後: クラスなら真 @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn is_class(&self, at: u64) -> bool {
        self.classes.contains_key(&at)
    }

    /// クラス `from` から上へ辿って最初に `selector` を自分で持つクラスの実装と、その上のクラス。インスタンス変数を片付ける
    /// `.cxx_destruct` を、下から順に一度ずつ呼ぶのに使う。
    ///
    /// # 契約
    /// - 後: 自分で持つ最初のクラスの実装と上のクラス @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn declared(&self, from: u64, selector: &[u8]) -> Option<(u64, Option<u64>)> {
        let mut next = Some(from);
        while let Some(at) = next {
            let class = self.classes.get(&at)?;
            if let Some(imp) = class.methods.get(selector) {
                return Some((*imp, class.superclass));
            }
            next = class.superclass;
        }
        None
    }

    /// クラス `class` が `ancestor` か、その下のクラスか。
    ///
    /// # 契約
    /// - 後: 上へ辿って `ancestor` があれば真 @test(sake-mac-core appkit::library::tests::every_name_has_its_place)
    #[must_use]
    pub fn inherits(&self, class: u64, ancestor: Ancestor) -> bool {
        let mut next = Some(class);
        while let Some(at) = next {
            if at == ancestor.0 {
                return self.classes.contains_key(&at);
            }
            next = self.classes.get(&at).and_then(|class| class.superclass);
        }
        false
    }

    /// クラス `class` のインスタンスのバイト数。
    ///
    /// # 契約
    /// - 後: ずらした後の大きさ @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn instance_size(&self, class: u64) -> Option<u32> {
        self.classes.get(&class).map(|class| class.instance_size)
    }

    /// クラス `class` の名前。
    ///
    /// # 契約
    /// - 後: 登録した名前。登録していなければ空 @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    #[must_use]
    pub fn name(&self, class: u64) -> &[u8] {
        self.classes.get(&class).map(|class| class.name.as_slice()).absent_default(Absent::NotFound)
    }

    /// 受け手に無いセレクタを送ったプロセスが、`abort` の前に標準エラーへ書く行 (objc4 の `objc_defaultForwardHandler`)。
    ///
    /// # 契約
    /// - 後: メタクラスが受けるなら `+`、他は `-` を付けた一行。`isa` が登録していない番地なら `None` @test(sake-mac-core objc::tests::an_unknown_selector_is_reported_as_objc4_does)
    #[must_use]
    pub fn unrecognized(&self, sent: &Unrecognized<'_>) -> Option<Vec<u8>> {
        let class = self.class_of(sent.isa)?;
        let (sign, kind) = if self.metas.contains_key(&sent.isa) { ('+', "class") } else { ('-', "instance") };
        let mut line = format!("objc[{}]: {sign}[", sent.process).into_bytes();
        line.extend_from_slice(self.name(class));
        line.push(b' ');
        line.extend_from_slice(sent.selector);
        line.extend_from_slice(format!("]: unrecognized selector sent to {kind} {:#x} (no message forward handler is installed)\n", sent.receiver).as_bytes());
        Some(line)
    }
}
