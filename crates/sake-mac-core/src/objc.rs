//! Objective-C のランタイムの判断: クラスの表、インスタンス変数の位置の決め直し、メッセージを受けるメソッドの探し方。
//!
//! 形と順は Apple の公開ソース objc4 (`objc-runtime-new.mm` の `realizeClass`・`moveIvars`・`lookUpImpOrForward`)。
//! 番地は置いた後の番地。ゲストのメモリを書くこととメソッドを呼ぶことは呼ぶ側が行う。

pub mod image;
pub mod library;
pub mod objects;
pub mod returns;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

/// インスタンス変数の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ivar {
    /// 位置を持つ 4 バイトの番地。
    pub slot: u64,
    /// ファイルの決めた位置。
    pub offset: u32,
    /// 位置の揃え (2 の冪の指数。全てのビットが 1 なら 8 バイト)。
    pub alignment: u32,
}

/// メソッド: 名前と実装の番地。
pub type Methods = Vec<(Vec<u8>, u64)>;

/// 登録するクラス。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Definition {
    /// クラスの番地 (インスタンスの isa)。
    pub at: u64,
    /// メタクラスの番地 (クラスの isa)。
    pub meta: u64,
    /// 上のクラスの番地。根は `None`。
    pub superclass: Option<u64>,
    /// 名前。
    pub name: Vec<u8>,
    /// 自分のインスタンス変数の始まり。
    pub instance_start: u32,
    /// インスタンスのバイト数。
    pub instance_size: u32,
    /// インスタンスメソッド。
    pub methods: Methods,
    /// クラスメソッド。
    pub class_methods: Methods,
    /// インスタンス変数。
    pub ivars: Vec<Ivar>,
}

/// カテゴリ: `class` に後から足すメソッド。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extension {
    /// 足す先のクラスの番地。
    pub class: u64,
    /// インスタンスメソッド。
    pub methods: Methods,
    /// クラスメソッド。
    pub class_methods: Methods,
}

/// 登録できない理由 (番地はそのクラス)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unloadable {
    /// 上のクラスが登録されていない。
    Superclass(u64),
    /// 上のクラスを辿ると自分に戻る。
    Cycle(u64),
    /// 同じ番地を二つのクラスかメタクラスが使う。
    Duplicate(u64),
    /// カテゴリの足す先が無い。
    Extended(u64),
    /// インスタンスの大きさや揃えが 4 GiB を超える。
    Size(u64),
}

/// ゲストの 4 バイトの欄へ書く、決め直したインスタンス変数の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slide {
    /// 欄の番地。
    pub slot: u64,
    /// 新しい位置。
    pub offset: u32,
}

struct Class {
    superclass: Option<u64>,
    meta: u64,
    name: Vec<u8>,
    instance_size: u32,
    methods: BTreeMap<Vec<u8>, u64>,
    class_methods: BTreeMap<Vec<u8>, u64>,
}

/// 下のクラスかどうかを聞く、上のクラスの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ancestor(pub u64);

/// 登録したクラスの表。
pub struct Runtime {
    classes: BTreeMap<u64, Class>,
    /// メタクラスの番地から、クラスの番地。
    metas: BTreeMap<u64, u64>,
}

/// 上のクラスの大きさ `inherited` に合わせて、`class` のインスタンス変数をずらす。大きさを返す。
fn slide(class: &Definition, inherited: u32, slides: &mut Vec<Slide>) -> Option<u32> {
    let Some(overlap) = inherited.checked_sub(class.instance_start).filter(|overlap| *overlap > 0) else {
        return Some(class.instance_size);
    };
    let mut widest = 1_u32;
    for ivar in &class.ivars {
        let alignment = if ivar.alignment == u32::MAX { 8 } else { 1_u32.checked_shl(ivar.alignment)? };
        widest = widest.max(alignment);
    }
    // 揃えを保つため、一番大きい揃えの倍数だけずらす
    let overlap = overlap.checked_next_multiple_of(widest)?;
    for ivar in &class.ivars {
        slides.push(Slide { slot: ivar.slot, offset: ivar.offset.checked_add(overlap)? });
    }
    class.instance_size.checked_add(overlap)
}

/// 名前の表にする。同じ名前は先のものが残る。
fn table(methods: &[(Vec<u8>, u64)]) -> BTreeMap<Vec<u8>, u64> {
    let mut table = BTreeMap::new();
    for (name, imp) in methods {
        if !table.contains_key(name) {
            table.insert(name.clone(), *imp);
        }
    }
    table
}

impl Runtime {
    /// クラスの無い表。
    #[must_use]
    pub const fn empty() -> Self {
        Self { classes: BTreeMap::new(), metas: BTreeMap::new() }
    }

    /// `definitions` のクラスに `extensions` を足して登録し、ゲストに書くインスタンス変数の位置を返す。クラスの順は問わない。
    ///
    /// # 契約
    /// - 拒む: 上のクラスが無い・巡る、番地が重なる、カテゴリの足す先が無い、大きさが 4 GiB を超えるものは `Unloadable` @test(sake-mac-core objc::tests::a_broken_table_is_refused)
    /// - 後: 上のクラスと重ならない位置のインスタンス変数。後のカテゴリのメソッドが、先のカテゴリとクラスの同じ名前に勝つ @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    ///
    /// 篩型で絞らない: どの番地と大きさでも (扱えなければ拒む)
    pub fn new(definitions: &[Definition], extensions: &[Extension]) -> Result<(Self, Vec<Slide>), Unloadable> {
        let mut pending = BTreeMap::new();
        let mut metas = BTreeMap::new();
        for class in definitions {
            if class.at == class.meta || pending.contains_key(&class.at) || metas.contains_key(&class.at) {
                return Err(Unloadable::Duplicate(class.at));
            }
            if pending.contains_key(&class.meta) || metas.insert(class.meta, class.at).is_some() {
                return Err(Unloadable::Duplicate(class.meta));
            }
            pending.insert(class.at, class);
        }
        let mut classes: BTreeMap<u64, Class> = BTreeMap::new();
        let mut slides = Vec::new();
        for class in definitions {
            // 登録していない上のクラスを、下から順に集める
            let mut chain = Vec::new();
            let mut next = Some(class);
            while let Some(class) = next.filter(|class| !classes.contains_key(&class.at)) {
                if chain.len() >= definitions.len() {
                    return Err(Unloadable::Cycle(class.at));
                }
                chain.push(class);
                next = match class.superclass {
                    None => None,
                    Some(superclass) => Some(*pending.get(&superclass).ok_or(Unloadable::Superclass(class.at))?),
                };
            }
            while let Some(class) = chain.pop() {
                let inherited = class.superclass.and_then(|superclass| classes.get(&superclass)).map(|superclass| superclass.instance_size);
                let size = match inherited {
                    None => class.instance_size,
                    Some(inherited) => slide(class, inherited, &mut slides).ok_or(Unloadable::Size(class.at))?,
                };
                let registered = Class { superclass: class.superclass, meta: class.meta, name: class.name.clone(), instance_size: size, methods: table(&class.methods), class_methods: table(&class.class_methods) };
                classes.insert(class.at, registered);
            }
        }
        for extension in extensions {
            let class = classes.get_mut(&extension.class).ok_or(Unloadable::Extended(extension.class))?;
            // (一つのカテゴリの中では先のもの、カテゴリの間では後のものが勝つ)
            for (name, imp) in table(&extension.methods) {
                class.methods.insert(name, imp);
            }
            for (name, imp) in table(&extension.class_methods) {
                class.class_methods.insert(name, imp);
            }
        }
        Ok((Self { classes, metas }, slides))
    }

    /// `isa` (クラスかメタクラスの番地) を持つものが `selector` を受けるときの実装。受けるものが無ければ `None`。
    ///
    /// # 契約
    /// - 後: 自分から上へ辿って最初のメソッド。クラスへ送ったものは、クラスメソッドを根まで探し、無ければ根のインスタンスメソッド @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    ///
    /// 篩型で絞らない: どの番地でも (登録していなければ None)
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
    ///
    /// 篩型で絞らない: どの番地でも (登録していなければ None)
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
    ///
    /// 篩型で絞らない: どの番地でも (登録していなければ None)
    #[must_use]
    pub fn class_of(&self, isa: u64) -> Option<u64> {
        self.metas.get(&isa).copied().or_else(|| self.classes.contains_key(&isa).then_some(isa))
    }

    /// クラス `class` の isa (メタクラス) 。
    ///
    /// # 契約
    /// - 後: 登録したメタクラスの番地 @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    ///
    /// 篩型で絞らない: どの番地でも (登録していなければ None)
    #[must_use]
    pub fn meta(&self, class: u64) -> Option<u64> {
        self.classes.get(&class).map(|class| class.meta)
    }

    /// `at` が登録したクラスの番地か (メタクラスは違う)。
    ///
    /// # 契約
    /// - 後: クラスなら真 @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    ///
    /// 篩型で絞らない: どの番地でも
    #[must_use]
    pub fn is_class(&self, at: u64) -> bool {
        self.classes.contains_key(&at)
    }

    /// クラス `from` から上へ辿って最初に `selector` を自分で持つクラスの実装と、その上のクラス。インスタンス変数を片付ける
    /// `.cxx_destruct` を、下から順に一度ずつ呼ぶのに使う。
    ///
    /// # 契約
    /// - 後: 自分で持つ最初のクラスの実装と上のクラス @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    ///
    /// 篩型で絞らない: どの番地でも (登録していなければ None)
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
    ///
    /// 篩型で絞らない: どの番地でも (登録していなければ偽)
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
    ///
    /// 篩型で絞らない: どの番地でも (登録していなければ None)
    #[must_use]
    pub fn instance_size(&self, class: u64) -> Option<u32> {
        self.classes.get(&class).map(|class| class.instance_size)
    }

    /// クラス `class` の名前。
    ///
    /// # 契約
    /// - 後: 登録した名前。登録していなければ空 @test(sake-mac-core objc::tests::lookup_and_layout_match_the_model)
    ///
    /// 篩型で絞らない: どの番地でも (登録していなければ空)
    #[must_use]
    pub fn name(&self, class: u64) -> &[u8] {
        self.classes.get(&class).map(|class| class.name.as_slice()).absent_default(Absent::NotFound)
    }

    /// 受け手に無いセレクタを送ったプロセスが、`abort` の前に標準エラーへ書く行 (objc4 の `objc_defaultForwardHandler`)。
    ///
    /// # 契約
    /// - 後: メタクラスが受けるなら `+`、他は `-` を付けた一行。`isa` が登録していない番地なら `None` @test(sake-mac-core objc::tests::an_unknown_selector_is_reported_as_objc4_does)
    ///
    /// 篩型で絞らない: どの番地と名前でも (登録していなければ None)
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

#[cfg(test)]
mod tests;
