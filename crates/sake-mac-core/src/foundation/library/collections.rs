//! `NSArray`・`NSMutableArray`・`NSDictionary`・`NSMutableDictionary`: 中身はホストが持つ。
//!
//! 中身を外すメソッドは、ホストが外したオブジェクトを一つずつ返し、機械語が `objc_release` する。手放すのはその場で
//! (`guest/mac/golden/appkit-collections.stdout`)。

use crate::objc::Methods;
use crate::objc::library::{Call, Code};

/// 配列と辞書の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collection {
    /// `+array`
    NewArray,
    /// `-[NSArray init]`
    InitArray,
    /// `+arrayWithObject:`
    ArrayWithObject,
    /// `+arrayWithObjects:`
    ArrayWithObjects,
    /// `+dictionary`
    NewDictionary,
    /// `-[NSDictionary init]`
    InitDictionary,
    /// `+dictionaryWithObject:forKey:`
    DictionaryWithObject,
    /// `-count`
    Count,
    /// `-objectAtIndex:` と `-objectAtIndexedSubscript:`
    ObjectAt,
    /// `-firstObject`
    First,
    /// `-lastObject`
    Last,
    /// `-addObject:`
    Add,
    /// `-insertObject:atIndex:`
    Insert,
    /// `-replaceObjectAtIndex:withObject:`
    Replace,
    /// `-setObject:atIndexedSubscript:`
    SetAt,
    /// `-removeObjectAtIndex:`
    RemoveAt,
    /// `-removeLastObject`
    RemoveLast,
    /// `-removeAllObjects` と、解放するときの中身
    RemoveAll,
    /// `-objectForKey:` と `-objectForKeyedSubscript:`
    Lookup,
    /// `-setObject:forKey:`
    Set,
    /// `-setObject:forKeyedSubscript:`
    SetKeyed,
    /// `-removeObjectForKey:`
    RemoveKey,
    /// 外したオブジェクトを一つ返す (無ければ 0)。
    Dropped,
}

/// 配列と辞書の機械語が呼ぶ libobjc の関数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Releasing {
    /// `objc_release`
    pub release: u64,
    /// `-[NSObject dealloc]`
    pub dealloc: u64,
}

/// メソッドの表。
#[derive(Debug)]
pub(super) struct Tables {
    pub(super) array: Methods,
    pub(super) array_class: Methods,
    pub(super) mutable_array: Methods,
    pub(super) dictionary: Methods,
    pub(super) dictionary_class: Methods,
    pub(super) mutable_dictionary: Methods,
}

/// ホストを呼んで戻る。4 番目の引数は R10 に移す (syscall は RCX を壊す)。
fn asking(code: &mut Code, collection: Collection) -> u64 {
    let at = code.begin();
    // mov r10, rcx
    code.put(&[0x49, 0x89, 0xCA]);
    code.host(Call::Collection(collection));
    code.put(&[0xC3]);
    at
}

/// ホストに外させて、外したものを全て手放す。RBX は受け手。
fn dropping(code: &mut Code, collection: Collection, release: u64) {
    // mov r10, rcx
    code.put(&[0x49, 0x89, 0xCA]);
    code.host(Call::Collection(collection));
    dropping_all(code, release);
}

/// ホストが外したものを、全て手放す。
pub(super) fn dropping_all(code: &mut Code, release: u64) {
    // 次: 外したものを聞く ; test rax, rax ; jz 終わり ; mov rdi, rax ; call release ; jmp 次
    code.host(Call::Collection(Collection::Dropped));
    code.put(&[0x48, 0x85, 0xC0, 0x74, 0x12, 0x48, 0x89, 0xC7]);
    code.call(release);
    // (聞くのに 7、確かめて移すのに 8、呼ぶのに 13、戻るのに 2 バイト)
    code.put(&[0xEB, 0_u8.wrapping_sub(30)]);
}

/// 外すメソッド: ホストに外させて、外したものを手放して戻る。
pub(super) fn removing(code: &mut Code, collection: Collection, release: u64) -> u64 {
    let at = code.begin();
    // push rbx
    code.put(&[0x53]);
    dropping(code, collection, release);
    // pop rbx ; ret
    code.put(&[0x5B, 0xC3]);
    at
}

/// `-dealloc`: 中身を手放して、`NSObject` の `-dealloc` に続ける。
pub(super) fn ending(code: &mut Code, releasing: Releasing) -> u64 {
    let at = code.begin();
    // push rbx ; mov rbx, rdi
    code.put(&[0x53, 0x48, 0x89, 0xFB]);
    dropping(code, Collection::RemoveAll, releasing.release);
    // mov rdi, rbx ; pop rbx ; mov r11, dealloc ; jmp r11
    code.put(&[0x48, 0x89, 0xDF, 0x5B, 0x49, 0xBB]);
    code.put(&releasing.dealloc.to_le_bytes());
    code.put(&[0x41, 0xFF, 0xE3]);
    at
}

/// `-[NSArray enumerateObjectsUsingBlock:]`。`count` と `object_at` は同じ配列の呼び口。ブロックが `*stop` に 0 でない値を
/// 書けば、そこで終わる。
fn enumerate(code: &mut Code, count: u64, object_at: u64) -> u64 {
    let at = code.begin();
    // push rbx ; push r12 ; push r13 ; sub rsp, 16 ; mov rbx, rdi ; mov r12, rdx ; xor r13d, r13d ; mov byte [rsp], 0
    code.put(&[0x53, 0x41, 0x54, 0x41, 0x55, 0x48, 0x83, 0xEC, 0x10, 0x48, 0x89, 0xFB, 0x49, 0x89, 0xD4, 0x45, 0x31, 0xED, 0xC6, 0x04, 0x24, 0x00]);
    // 次: mov rdi, rbx ; call count ; cmp r13, rax ; jae 終わり
    code.put(&[0x48, 0x89, 0xDF]);
    code.call(count);
    code.put(&[0x49, 0x39, 0xC5, 0x73, 0x2F]);
    // mov rdi, rbx ; mov rdx, r13 ; call object_at
    code.put(&[0x48, 0x89, 0xDF, 0x4C, 0x89, 0xEA]);
    code.call(object_at);
    // mov rsi, rax ; mov rdi, r12 ; mov rdx, r13 ; mov rcx, rsp ; call [r12+16] ; cmp byte [rsp], 0 ; jne 終わり ; inc r13 ; jmp 次
    code.put(&[0x48, 0x89, 0xC6, 0x4C, 0x89, 0xE7, 0x4C, 0x89, 0xEA, 0x48, 0x89, 0xE1, 0x41, 0xFF, 0x54, 0x24, 0x10, 0x80, 0x3C, 0x24, 0x00, 0x75, 0x05, 0x49, 0xFF, 0xC5, 0xEB, 0xBC]);
    // 終わり: add rsp, 16 ; pop r13 ; pop r12 ; pop rbx ; ret
    code.put(&[0x48, 0x83, 0xC4, 0x10, 0x41, 0x5D, 0x41, 0x5C, 0x5B, 0xC3]);
    at
}

/// `code` に呼び口を置いて、表を返す。
pub(super) fn tables(code: &mut Code, releasing: Releasing) -> Tables {
    use Collection::{Add, ArrayWithObject, ArrayWithObjects, Count, DictionaryWithObject, First, InitArray, InitDictionary, Insert, Last, Lookup, NewArray, NewDictionary, ObjectAt, RemoveAll, RemoveAt, RemoveKey, RemoveLast, Replace, Set, SetAt, SetKeyed};
    let [count, object_at] = [Count, ObjectAt].map(|collection| asking(code, collection));
    let [array_new, array_init, with_one, with_many] = [NewArray, InitArray, ArrayWithObject, ArrayWithObjects].map(|collection| asking(code, collection));
    let [dictionary_new, dictionary_init, with_pair, lookup] = [NewDictionary, InitDictionary, DictionaryWithObject, Lookup].map(|collection| asking(code, collection));
    let [first, last] = [First, Last].map(|collection| asking(code, collection));
    let [add, insert, replace, set_at, remove_at, remove_last, remove_all, set, set_keyed, remove_key] = [Add, Insert, Replace, SetAt, RemoveAt, RemoveLast, RemoveAll, Set, SetKeyed, RemoveKey].map(|collection| removing(code, collection, releasing.release));
    let enumerated = enumerate(code, count, object_at);
    let dealloc = ending(code, releasing);
    let methods = |list: &[(&[u8], u64)]| list.iter().map(|(name, at)| (name.to_vec(), *at)).collect();
    Tables {
        array: methods(&[(b"init", array_init), (b"count", count), (b"objectAtIndex:", object_at), (b"objectAtIndexedSubscript:", object_at), (b"firstObject", first), (b"lastObject", last), (b"enumerateObjectsUsingBlock:", enumerated), (b"dealloc", dealloc)]),
        array_class: methods(&[(b"array", array_new), (b"arrayWithObject:", with_one), (b"arrayWithObjects:", with_many)]),
        mutable_array: methods(&[(b"addObject:", add), (b"insertObject:atIndex:", insert), (b"replaceObjectAtIndex:withObject:", replace), (b"setObject:atIndexedSubscript:", set_at), (b"removeObjectAtIndex:", remove_at), (b"removeLastObject", remove_last), (b"removeAllObjects", remove_all)]),
        dictionary: methods(&[(b"init", dictionary_init), (b"count", count), (b"objectForKey:", lookup), (b"objectForKeyedSubscript:", lookup), (b"dealloc", dealloc)]),
        dictionary_class: methods(&[(b"dictionary", dictionary_new), (b"dictionaryWithObject:forKey:", with_pair)]),
        mutable_dictionary: methods(&[(b"setObject:forKey:", set), (b"setObject:forKeyedSubscript:", set_keyed), (b"removeObjectForKey:", remove_key), (b"removeAllObjects", remove_all)]),
    }
}
