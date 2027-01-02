//! Objective-C のランタイムの判断: クラスの表、インスタンス変数の位置の決め直し、メッセージを受けるメソッドの探し方。
//!
//! 形と順は Apple の公開ソース objc4 (`objc-runtime-new.mm` の `realizeClass`・`moveIvars`・`lookUpImpOrForward`)。
//! 番地は置いた後の番地。ゲストのメモリを書くこととメソッドを呼ぶことは呼ぶ側が行う。

pub mod image;
pub mod library;
mod lookup;
pub mod objects;
mod reflection;
pub mod returns;
pub mod weak;

use sake_ordered::BTreeMap;

pub use lookup::{Ancestor, Unrecognized};
pub use reflection::{Declared, Side, Unregistered, documented_by_root};

/// インスタンス変数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ivar {
    /// 名前。
    pub name: Vec<u8>,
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

#[derive(Clone)]
struct Class {
    superclass: Option<u64>,
    meta: u64,
    name: Vec<u8>,
    instance_size: u32,
    /// 自分のインスタンス変数の名前から、決め直した後の位置と、位置を持つ欄の番地。
    ivars: BTreeMap<Vec<u8>, (u32, u64)>,
    methods: BTreeMap<Vec<u8>, u64>,
    class_methods: BTreeMap<Vec<u8>, u64>,
}

/// 登録したクラスの表。
#[derive(Clone)]
pub struct Runtime {
    classes: BTreeMap<u64, Class>,
    /// メタクラスの番地から、クラスの番地。
    metas: BTreeMap<u64, u64>,
}

/// 上のクラスに合わせて決めた、クラスの大きさと、インスタンス変数をずらすバイト数。
#[derive(Clone, Copy)]
struct Laid {
    size: u32,
    moved: u32,
}

/// 上のクラスの大きさ `inherited` に合わせて、`class` のインスタンス変数をずらす。
fn slide(class: &Definition, inherited: u32, slides: &mut Vec<Slide>) -> Option<Laid> {
    let Some(overlap) = inherited.checked_sub(class.instance_start).filter(|overlap| *overlap > 0) else {
        return Some(Laid { size: class.instance_size, moved: 0 });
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
    Some(Laid { size: class.instance_size.checked_add(overlap)?, moved: overlap })
}

/// 名前から位置。同じ名前は先のものが残る。
fn placed(ivars: &[Ivar], moved: u32) -> Option<BTreeMap<Vec<u8>, (u32, u64)>> {
    let mut placed = BTreeMap::new();
    for ivar in ivars {
        if !placed.contains_key(&ivar.name) {
            placed.insert(ivar.name.clone(), (ivar.offset.checked_add(moved)?, ivar.slot));
        }
    }
    Some(placed)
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
                let Laid { size, moved } = match inherited {
                    None => Laid { size: class.instance_size, moved: 0 },
                    Some(inherited) => slide(class, inherited, &mut slides).ok_or(Unloadable::Size(class.at))?,
                };
                let ivars = placed(&class.ivars, moved).ok_or(Unloadable::Size(class.at))?;
                let registered = Class { superclass: class.superclass, meta: class.meta, name: class.name.clone(), instance_size: size, ivars, methods: table(&class.methods), class_methods: table(&class.class_methods) };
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
}

#[cfg(test)]
mod tests;
