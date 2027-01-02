//! ランタイムの関数の呼び口: クラスとメソッドと変数への問い合わせ、セレクタ、弱い参照。判断はホストが持つ。

use super::Code;
use super::calls::Call;

/// ホストの行うランタイムの関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reflect {
    /// `class_getName`
    ClassName,
    /// `class_getSuperclass`
    Superclass,
    /// `class_isMetaClass`
    IsMeta,
    /// `class_getInstanceSize`
    InstanceSize,
    /// `class_respondsToSelector`
    Responds,
    /// `class_getInstanceMethod`
    InstanceMethod,
    /// `class_addMethod`
    AddMethod,
    /// `class_replaceMethod`
    ReplaceMethod,
    /// `method_setImplementation`
    SetImplementation,
    /// `class_getInstanceVariable`
    InstanceVariable,
    /// `ivar_getName`
    IvarName,
    /// `ivar_getOffset`
    IvarOffset,
    /// `object_getIvar`
    GetIvar,
    /// `object_setIvar`
    SetIvar,
    /// `object_getClass`
    ObjectClass,
    /// `objc_getClass` と `objc_lookUpClass`
    FindClass,
    /// `objc_getRequiredClass`
    RequiredClass,
    /// `objc_getMetaClass`
    MetaClass,
    /// `sel_registerName` と `sel_getUid`
    Selector,
    /// `sel_getName`
    SelectorName,
    /// `objc_storeWeak`
    StoreWeak,
    /// `objc_loadWeak`
    LoadWeak,
    /// `objc_destroyWeak`
    DestroyWeak,
    /// `NSStringFromSelector`
    SelectorString,
}

/// libobjc の名前と関数の表。
const FUNCTIONS: [(&[u8], Reflect); 25] = [
    (b"_class_getName", Reflect::ClassName),
    (b"_class_getSuperclass", Reflect::Superclass),
    (b"_class_isMetaClass", Reflect::IsMeta),
    (b"_class_getInstanceSize", Reflect::InstanceSize),
    (b"_class_respondsToSelector", Reflect::Responds),
    (b"_class_getInstanceMethod", Reflect::InstanceMethod),
    (b"_class_addMethod", Reflect::AddMethod),
    (b"_class_replaceMethod", Reflect::ReplaceMethod),
    (b"_method_setImplementation", Reflect::SetImplementation),
    (b"_class_getInstanceVariable", Reflect::InstanceVariable),
    (b"_ivar_getName", Reflect::IvarName),
    (b"_ivar_getOffset", Reflect::IvarOffset),
    (b"_object_getIvar", Reflect::GetIvar),
    (b"_object_setIvar", Reflect::SetIvar),
    (b"_object_getClass", Reflect::ObjectClass),
    (b"_objc_getClass", Reflect::FindClass),
    (b"_objc_lookUpClass", Reflect::FindClass),
    (b"_objc_getRequiredClass", Reflect::RequiredClass),
    (b"_objc_getMetaClass", Reflect::MetaClass),
    (b"_sel_registerName", Reflect::Selector),
    (b"_sel_getUid", Reflect::Selector),
    (b"_sel_getName", Reflect::SelectorName),
    (b"_objc_storeWeak", Reflect::StoreWeak),
    (b"_objc_loadWeak", Reflect::LoadWeak),
    (b"_objc_destroyWeak", Reflect::DestroyWeak),
];

/// 全ての呼び出し (番号の順)。
const EVERY: [Reflect; 24] = [
    Reflect::ClassName, Reflect::Superclass, Reflect::IsMeta, Reflect::InstanceSize, Reflect::Responds, Reflect::InstanceMethod,
    Reflect::AddMethod, Reflect::ReplaceMethod, Reflect::SetImplementation, Reflect::InstanceVariable, Reflect::IvarName,
    Reflect::IvarOffset, Reflect::GetIvar, Reflect::SetIvar, Reflect::ObjectClass, Reflect::FindClass, Reflect::RequiredClass,
    Reflect::MetaClass, Reflect::Selector, Reflect::SelectorName, Reflect::StoreWeak, Reflect::LoadWeak, Reflect::DestroyWeak,
    Reflect::SelectorString,
];

impl Reflect {
    /// 全て (番号の順)。
    pub fn every() -> impl Iterator<Item = Reflect> {
        EVERY.into_iter()
    }
}

/// 呼び口を置いて、名前と番地を返す。
pub(super) fn functions(code: &mut Code) -> impl Iterator<Item = (&'static [u8], u64)> {
    FUNCTIONS.map(|(name, function)| (name, code.ask(Call::Reflect(function)))).into_iter()
}
