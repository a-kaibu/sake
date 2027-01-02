//! ランタイムの関数 (`class_*`・`ivar_*`) が聞くことと、メソッドの足し替え。動きは実機の記録
//! (`guest/mac/golden/appkit-runtime.stdout`)。

use super::Runtime;

/// ルートのクラスが実機では応えるが、このランタイムに実装の無いことがあるメソッド。持たないと答えると嘘になる。
const ROOT: [&[u8]; 47] = [
    b"load", b"initialize", b"allocWithZone:", b"finalize", b"copy", b"mutableCopy", b"instancesRespondToSelector:",
    b"conformsToProtocol:", b"methodForSelector:", b"instanceMethodForSelector:", b"doesNotRecognizeSelector:",
    b"forwardingTargetForSelector:", b"forwardInvocation:", b"methodSignatureForSelector:", b"instanceMethodSignatureForSelector:",
    b"allowsWeakReference", b"retainWeakReference", b"isSubclassOfClass:", b"resolveClassMethod:", b"resolveInstanceMethod:",
    b"superclass", b"description", b"debugDescription", b"self", b"performSelector:", b"performSelector:withObject:",
    b"performSelector:withObject:withObject:", b"isProxy", b"isKindOfClass:", b"isMemberOfClass:", b"respondsToSelector:",
    b"zone", b"valueForKey:", b"setValue:forKey:", b"valueForKeyPath:", b"setValue:forKeyPath:",
    b"addObserver:forKeyPath:options:context:", b"removeObserver:forKeyPath:", b"performSelectorOnMainThread:withObject:waitUntilDone:",
    b"performSelector:withObject:afterDelay:", b"awakeFromNib", b"copyWithZone:", b"mutableCopyWithZone:", b"hash", b"isEqual:",
    b"retainCount", b"dealloc",
];

/// `selector` がルートのクラスの文書にあるメソッドか。
///
/// # 契約
/// - 後: 表にあるものだけ真 @test(sake-mac-core objc::tests::reflection_matches_the_model)
#[must_use]
pub fn documented_by_root(selector: &[u8]) -> bool {
    ROOT.contains(&selector)
}

/// 登録していないクラスかメタクラスの番地だった。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unregistered;

/// クラスの構造体の大きさ (メタクラスのオブジェクトの大きさ)。
const STRUCT: u64 = 40;

/// クラスのどちらの表か。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    /// インスタンスメソッド。
    Instance,
    /// クラスメソッド。
    Class,
}

/// メソッドを定めたクラスと表。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Declared {
    /// クラスの番地。
    pub class: u64,
    /// 表。
    pub side: Side,
}

impl Runtime {
    /// `isa` (クラスかメタクラスの番地) の指すクラスと表。
    fn side(&self, isa: u64) -> Option<Declared> {
        match self.metas.get(&isa) {
            Some(class) => Some(Declared { class: *class, side: Side::Class }),
            None => self.classes.contains_key(&isa).then_some(Declared { class: isa, side: Side::Instance }),
        }
    }

    /// `class_isMetaClass`。
    ///
    /// # 契約
    /// - 後: メタクラスの番地だけ真 @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn is_meta(&self, isa: u64) -> bool {
        self.metas.contains_key(&isa)
    }

    /// `class_getName`: クラスとメタクラスは同じ名前。
    ///
    /// # 契約
    /// - 後: 登録した名前 @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn class_name(&self, isa: u64) -> Option<&[u8]> {
        self.classes.get(&self.side(isa)?.class).map(|class| class.name.as_slice())
    }

    /// `class_getSuperclass`: メタクラスの上は上のクラスのメタクラスで、根のメタクラスの上は根のクラス。根のクラスの上は無い (0)。
    ///
    /// # 契約
    /// - 拒む: 登録していない番地は [`Unregistered`]
    /// - 後: 上のクラスかメタクラス (根のクラスには無いので `None`) @test(sake-mac-core objc::tests::reflection_matches_the_model)
    pub fn superclass(&self, isa: u64) -> Result<Option<u64>, Unregistered> {
        let Declared { class, side } = self.side(isa).ok_or(Unregistered)?;
        let above = self.classes.get(&class).ok_or(Unregistered)?.superclass;
        match (side, above) {
            (Side::Instance, above) => Ok(above),
            (Side::Class, Some(above)) => self.meta(above).map(Some).ok_or(Unregistered),
            (Side::Class, None) => Ok(Some(class)),
        }
    }

    /// `object_getClass` をクラスに聞いた答え: クラスはメタクラス、メタクラスは根のメタクラス。
    ///
    /// # 契約
    /// - 後: 登録したメタクラス @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn isa(&self, isa: u64) -> Option<u64> {
        let Declared { mut class, side } = self.side(isa)?;
        if side == Side::Class {
            // (根は登録の時に巡らないと確かめてある)
            while let Some(above) = self.classes.get(&class)?.superclass {
                class = above;
            }
        }
        self.meta(class)
    }

    /// `class_getInstanceSize`: 8 の倍数にした大きさ。メタクラスのオブジェクトはクラスの構造体。
    ///
    /// # 契約
    /// - 後: 8 の倍数 @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn aligned_size(&self, isa: u64) -> Option<u64> {
        let Declared { class, side } = self.side(isa)?;
        match side {
            Side::Class => Some(STRUCT),
            Side::Instance => u64::from(self.classes.get(&class)?.instance_size).checked_next_multiple_of(8),
        }
    }

    /// `isa` を持つものが `selector` を受けるメソッドを定めた所。探す順は [`Runtime::lookup`] と同じ。
    ///
    /// # 契約
    /// - 後: その所の実装が `lookup` の答え @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn declaring(&self, isa: u64, selector: &[u8]) -> Option<Declared> {
        let Declared { mut class, mut side } = self.side(isa)?;
        loop {
            let found = Declared { class, side };
            if self.declared_at(found, selector).is_some() {
                return Some(found);
            }
            match self.classes.get(&class)?.superclass {
                Some(above) => class = above,
                // (クラスへ送ったものは、クラスメソッドを根まで探した後に根のインスタンスメソッド)
                None if side == Side::Class => side = Side::Instance,
                None => return None,
            }
        }
    }

    /// `place` の表の `selector` の実装。
    ///
    /// # 契約
    /// - 後: その表だけを見る @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn declared_at(&self, place: Declared, selector: &[u8]) -> Option<u64> {
        let class = self.classes.get(&place.class)?;
        let table = match place.side {
            Side::Instance => &class.methods,
            Side::Class => &class.class_methods,
        };
        table.get(selector).copied()
    }

    /// `class_replaceMethod` と `method_setImplementation`: `place` の表の `selector` を `imp` にして、前の実装 (その表に無かったなら `None`) を返す。
    ///
    /// # 契約
    /// - 拒む: 登録していないクラスは [`Unregistered`]
    /// - 後: その表の `selector` は `imp` @test(sake-mac-core objc::tests::reflection_matches_the_model)
    pub fn replace(&mut self, place: Declared, selector: &[u8], imp: u64) -> Result<Option<u64>, Unregistered> {
        let class = self.classes.get_mut(&place.class).ok_or(Unregistered)?;
        let table = match place.side {
            Side::Instance => &mut class.methods,
            Side::Class => &mut class.class_methods,
        };
        Ok(table.insert(selector.to_vec(), imp))
    }

    /// `isa` の指すクラス自身の表 (`class_addMethod` の足す先)。
    ///
    /// # 契約
    /// - 後: メタクラスはクラスメソッドの表 @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn own_table(&self, isa: u64) -> Option<Declared> {
        self.side(isa)
    }

    /// `isa` から上に `among` のクラスかメタクラスがあるか。
    ///
    /// # 契約
    /// - 後: 自分か上にあれば真 @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn inherits_any(&self, isa: u64, among: &[u64]) -> bool {
        let mut next = self.side(isa).map(|place| place.class);
        while let Some(at) = next {
            if among.contains(&at) {
                return true;
            }
            next = self.classes.get(&at).and_then(|class| class.superclass);
        }
        false
    }

    /// `class_getInstanceVariable`: 名前の変数の、位置を持つ欄の番地。自分から上へ辿って最初のもの。
    ///
    /// # 契約
    /// - 後: [`Runtime::variable_at`] で戻る @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn variable(&self, isa: u64, name: &[u8]) -> Option<u64> {
        let mut next = Some(isa);
        while let Some(at) = next {
            let class = self.classes.get(&at)?;
            if let Some((_, slot)) = class.ivars.get(name) {
                return Some(*slot);
            }
            next = class.superclass;
        }
        None
    }

    /// 欄の番地が `slot` の変数の名前と位置。
    ///
    /// # 契約
    /// - 後: その欄の変数 @test(sake-mac-core objc::tests::reflection_matches_the_model)
    #[must_use]
    pub fn variable_at(&self, slot: u64) -> Option<(&[u8], u32)> {
        for class in self.classes.values() {
            for (name, (offset, at)) in &class.ivars {
                if *at == slot {
                    return Some((name, *offset));
                }
            }
        }
        None
    }
}
