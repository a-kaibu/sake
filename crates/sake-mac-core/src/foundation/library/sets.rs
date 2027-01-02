//! `NSSet` と `NSMutableSet`: 中身はホストが持ち、同じかどうかは機械語がオブジェクトに聞く。
//!
//! 探すときは、新しい物の `-hash` を一度呼び、同じ値の持っている物に順に `[持っている物 isEqual:新しい物]` を送る
//! (`guest/mac/golden/appkit-set.stdout`)。並びは決まっていないので、入れた順に返す。

use super::collections::{Collection, Releasing, dropping_all, ending, removing};
use crate::objc::Methods;
use crate::objc::library::{Call, Code, Named};

/// 集合の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetCall {
    /// `+set` と `+setWithCapacity:`
    New,
    /// `-init` と `-initWithCapacity:`
    Init,
    /// `+setWithObject:`
    WithObject,
    /// `+setWithObjects:`
    WithObjects,
    /// `+setWithArray:`
    WithArray,
    /// 作った集合に、次に入れる物を一つ返す (無ければ 0)。
    Pending,
    /// RDX の値を持つ物のうち、R10 番目を返す (無ければ 0)。
    Candidate,
    /// 値 R10 の物 RDX を足す。
    Add,
    /// 持っている物 RDX を外す (0 なら何もしない)。
    Remove,
    /// 二つの集合の数が同じか。
    SameCount,
    /// RDX 番目の物 (無ければ 0)。
    At,
    /// `-count`
    Count,
    /// `-anyObject`
    Any,
    /// `-allObjects`
    All,
    /// 実機で確かめていない使い方: 止める。
    Unmeasured,
}

impl SetCall {
    /// 全て (番号の順)。
    pub const ALL: [Self; 15] = [Self::New, Self::Init, Self::WithObject, Self::WithObjects, Self::WithArray, Self::Pending, Self::Candidate, Self::Add, Self::Remove, Self::SameCount, Self::At, Self::Count, Self::Any, Self::All, Self::Unmeasured];
}

/// メソッドの表。
#[derive(Debug)]
pub(super) struct Tables {
    pub(super) set: Methods,
    pub(super) set_class: Methods,
    pub(super) mutable_set: Methods,
    /// 中身で比べる入れ物の `-isEqual:` (同じ物だけが確かめた使い方)。
    pub(super) same: u64,
}

/// 前へ飛ぶ短い飛び先。`opcode` を置き、返した所を [`land`] に渡す。
fn ahead(code: &mut Code, opcode: u8) -> usize {
    code.put(&[opcode, 0]);
    code.bytes.len()
}

/// [`ahead`] の飛び先を、ここにする。
fn land(code: &mut Code, from: usize) {
    let distance = code.bytes.len().checked_sub(from).and_then(|distance| i8::try_from(distance).ok());
    if let (Some(distance), Some(at)) = (distance, from.checked_sub(1).and_then(|at| code.bytes.get_mut(at))) {
        [*at] = distance.to_le_bytes();
    }
}

/// `to` (ここより前の長さ) へ戻る。
fn back(code: &mut Code, to: usize) {
    let distance = code.bytes.len().checked_add(2).and_then(|after| after.checked_sub(to)).and_then(|distance| i8::try_from(distance).ok()).and_then(i8::checked_neg);
    // (収まらない距離は書けないので、そこで止まる命令にする)
    match distance {
        Some(distance) => {
            let [byte] = distance.to_le_bytes();
            code.put(&[0xEB, byte]);
        }
        None => code.put(&[0x0F, 0x0B]),
    }
}

/// `host` を呼ぶ。
fn host(code: &mut Code, call: SetCall) {
    code.host(Call::Set(call));
}

/// `rdi` の受け手に `named` を送る: mov rsi, 番号 はホストがする ; call r11
fn send(code: &mut Code, named: Named) {
    code.host(Call::SendNamed(named));
    code.put(&[0x41, 0xFF, 0xD3]);
}

/// RDI の集合から RDX と同じ物を探す。RAX は持っている物 (無ければ 0)、RDX は RDX の物の `-hash`。
fn lookup(code: &mut Code) -> u64 {
    let at = code.begin();
    // test rdx, rdx ; jnz 続き (nil は確かめていない)
    code.put(&[0x48, 0x85, 0xD2]);
    let present = ahead(code, 0x75);
    host(code, SetCall::Unmeasured);
    land(code, present);
    // push rbx ; push r12 ; push r13 ; push r14 ; sub rsp, 8 ; mov rbx, rdi ; mov r12, rdx ; mov rdi, rdx
    code.put(&[0x53, 0x41, 0x54, 0x41, 0x55, 0x41, 0x56, 0x48, 0x83, 0xEC, 0x08, 0x48, 0x89, 0xFB, 0x49, 0x89, 0xD4, 0x48, 0x89, 0xD7]);
    send(code, Named::Hash);
    // mov r13, rax ; xor r14d, r14d
    code.put(&[0x49, 0x89, 0xC5, 0x45, 0x31, 0xF6]);
    let next = code.bytes.len();
    // mov rdi, rbx ; mov rdx, r13 ; mov r10, r14
    code.put(&[0x48, 0x89, 0xDF, 0x4C, 0x89, 0xEA, 0x4D, 0x89, 0xF2]);
    host(code, SetCall::Candidate);
    // test rax, rax ; jz 終わり
    code.put(&[0x48, 0x85, 0xC0]);
    let none = ahead(code, 0x74);
    // mov [rsp], rax ; mov rdi, rax ; mov rdx, r12
    code.put(&[0x48, 0x89, 0x04, 0x24, 0x48, 0x89, 0xC7, 0x4C, 0x89, 0xE2]);
    send(code, Named::IsEqual);
    // test al, al ; jnz 見つけた
    code.put(&[0x84, 0xC0]);
    let hit = ahead(code, 0x75);
    // inc r14
    code.put(&[0x49, 0xFF, 0xC6]);
    back(code, next);
    land(code, hit);
    // mov rax, [rsp]
    code.put(&[0x48, 0x8B, 0x04, 0x24]);
    land(code, none);
    // mov rdx, r13 ; add rsp, 8 ; pop r14 ; pop r13 ; pop r12 ; pop rbx ; ret
    code.put(&[0x4C, 0x89, 0xEA, 0x48, 0x83, 0xC4, 0x08, 0x41, 0x5E, 0x41, 0x5D, 0x41, 0x5C, 0x5B, 0xC3]);
    at
}

/// `-addObject:`
fn add(code: &mut Code, lookup: u64) -> u64 {
    let at = code.begin();
    // push rbx ; push r12 ; sub rsp, 8 ; mov rbx, rdi ; mov r12, rdx
    code.put(&[0x53, 0x41, 0x54, 0x48, 0x83, 0xEC, 0x08, 0x48, 0x89, 0xFB, 0x49, 0x89, 0xD4]);
    code.relative(0xE8, lookup);
    // test rax, rax ; jnz 終わり
    code.put(&[0x48, 0x85, 0xC0]);
    let held = ahead(code, 0x75);
    // mov rdi, rbx ; mov r10, rdx ; mov rdx, r12
    code.put(&[0x48, 0x89, 0xDF, 0x49, 0x89, 0xD2, 0x4C, 0x89, 0xE2]);
    host(code, SetCall::Add);
    land(code, held);
    // add rsp, 8 ; pop r12 ; pop rbx ; ret
    code.put(&[0x48, 0x83, 0xC4, 0x08, 0x41, 0x5C, 0x5B, 0xC3]);
    at
}

/// `-containsObject:` と `-member:`
fn asked(code: &mut Code, lookup: u64, truth: bool) -> u64 {
    let at = code.begin();
    // sub rsp, 8
    code.put(&[0x48, 0x83, 0xEC, 0x08]);
    code.relative(0xE8, lookup);
    // add rsp, 8
    code.put(&[0x48, 0x83, 0xC4, 0x08]);
    if truth {
        // test rax, rax ; setne al ; movzx eax, al
        code.put(&[0x48, 0x85, 0xC0, 0x0F, 0x95, 0xC0, 0x0F, 0xB6, 0xC0]);
    }
    code.put(&[0xC3]);
    at
}

/// `-removeObject:`: 見つけた物をホストに外させて手放す。
fn remove(code: &mut Code, lookup: u64, release: u64) -> u64 {
    let at = code.begin();
    // push rbx ; mov rbx, rdi
    code.put(&[0x53, 0x48, 0x89, 0xFB]);
    code.relative(0xE8, lookup);
    // mov rdx, rax ; mov rdi, rbx
    code.put(&[0x48, 0x89, 0xC2, 0x48, 0x89, 0xDF]);
    host(code, SetCall::Remove);
    dropping_all(code, release);
    // pop rbx ; ret
    code.put(&[0x5B, 0xC3]);
    at
}

/// RDI の作った集合に、ホストの持つ物を順に入れて、集合を返す。
fn fill(code: &mut Code, add: u64) -> u64 {
    let at = code.begin();
    // push rbx ; mov rbx, rdi
    code.put(&[0x53, 0x48, 0x89, 0xFB]);
    let next = code.bytes.len();
    // mov rdi, rbx
    code.put(&[0x48, 0x89, 0xDF]);
    host(code, SetCall::Pending);
    // test rax, rax ; jz 終わり ; mov rdx, rax ; mov rdi, rbx
    code.put(&[0x48, 0x85, 0xC0]);
    let out = ahead(code, 0x74);
    code.put(&[0x48, 0x89, 0xC2, 0x48, 0x89, 0xDF]);
    code.relative(0xE8, add);
    back(code, next);
    land(code, out);
    // mov rax, rbx ; pop rbx ; ret
    code.put(&[0x48, 0x89, 0xD8, 0x5B, 0xC3]);
    at
}

/// 集合を作るクラスメソッド。
fn making(code: &mut Code, call: SetCall, fill: u64) -> u64 {
    let at = code.begin();
    // mov r10, rcx (可変長引数の二つめ。syscall は RCX を壊す)
    code.put(&[0x49, 0x89, 0xCA]);
    host(code, call);
    // mov rdi, rax
    code.put(&[0x48, 0x89, 0xC7]);
    code.relative(0xE9, fill);
    at
}

/// `-isEqualToSet:`: 数が同じで、相手の物が全てこの集合にある。
fn equal(code: &mut Code, lookup: u64) -> u64 {
    let at = code.begin();
    // push rbx ; push r12 ; push r13 ; mov rbx, rdi ; mov r12, rdx
    code.put(&[0x53, 0x41, 0x54, 0x41, 0x55, 0x48, 0x89, 0xFB, 0x49, 0x89, 0xD4]);
    host(code, SetCall::SameCount);
    // test rax, rax ; jz 終わり ; xor r13d, r13d
    code.put(&[0x48, 0x85, 0xC0]);
    let different = ahead(code, 0x74);
    code.put(&[0x45, 0x31, 0xED]);
    let next = code.bytes.len();
    // mov rdi, r12 ; mov rdx, r13
    code.put(&[0x4C, 0x89, 0xE7, 0x4C, 0x89, 0xEA]);
    host(code, SetCall::At);
    // test rax, rax ; jz 同じ ; mov rdx, rax ; mov rdi, rbx
    code.put(&[0x48, 0x85, 0xC0]);
    let all = ahead(code, 0x74);
    code.put(&[0x48, 0x89, 0xC2, 0x48, 0x89, 0xDF]);
    code.relative(0xE8, lookup);
    // test rax, rax ; jz 終わり ; inc r13
    code.put(&[0x48, 0x85, 0xC0]);
    let missing = ahead(code, 0x74);
    code.put(&[0x49, 0xFF, 0xC5]);
    back(code, next);
    land(code, all);
    // mov eax, 1
    code.put(&[0xB8, 0x01, 0x00, 0x00, 0x00]);
    land(code, different);
    land(code, missing);
    // pop r13 ; pop r12 ; pop rbx ; ret
    code.put(&[0x41, 0x5D, 0x41, 0x5C, 0x5B, 0xC3]);
    at
}

/// `-[NSSet enumerateObjectsUsingBlock:]`。ブロックは物と `stop` を受ける。
fn enumerate(code: &mut Code) -> u64 {
    let at = code.begin();
    // push rbx ; push r12 ; push r13 ; sub rsp, 16 ; mov rbx, rdi ; mov r12, rdx ; xor r13d, r13d ; mov byte [rsp], 0
    code.put(&[0x53, 0x41, 0x54, 0x41, 0x55, 0x48, 0x83, 0xEC, 0x10, 0x48, 0x89, 0xFB, 0x49, 0x89, 0xD4, 0x45, 0x31, 0xED, 0xC6, 0x04, 0x24, 0x00]);
    let next = code.bytes.len();
    // mov rdi, rbx ; mov rdx, r13
    code.put(&[0x48, 0x89, 0xDF, 0x4C, 0x89, 0xEA]);
    host(code, SetCall::At);
    // test rax, rax ; jz 終わり
    code.put(&[0x48, 0x85, 0xC0]);
    let end = ahead(code, 0x74);
    // mov rsi, rax ; mov rdi, r12 ; mov rdx, rsp ; call [r12+16] ; cmp byte [rsp], 0 ; jne 終わり ; inc r13
    code.put(&[0x48, 0x89, 0xC6, 0x4C, 0x89, 0xE7, 0x48, 0x89, 0xE2, 0x41, 0xFF, 0x54, 0x24, 0x10, 0x80, 0x3C, 0x24, 0x00]);
    let stopped = ahead(code, 0x75);
    code.put(&[0x49, 0xFF, 0xC5]);
    back(code, next);
    land(code, end);
    land(code, stopped);
    // add rsp, 16 ; pop r13 ; pop r12 ; pop rbx ; ret
    code.put(&[0x48, 0x83, 0xC4, 0x10, 0x41, 0x5D, 0x41, 0x5C, 0x5B, 0xC3]);
    at
}

/// 同じ物なら 1、他は確かめていないので止める。
fn identical(code: &mut Code) -> u64 {
    let at = code.begin();
    // cmp rdi, rdx ; je 同じ
    code.put(&[0x48, 0x39, 0xD7]);
    let same = ahead(code, 0x74);
    host(code, SetCall::Unmeasured);
    land(code, same);
    // mov eax, 1 ; ret
    code.put(&[0xB8, 0x01, 0x00, 0x00, 0x00, 0xC3]);
    at
}

/// `code` に呼び口を置いて、表を返す。
pub(super) fn tables(code: &mut Code, releasing: Releasing) -> Tables {
    let lookup = lookup(code);
    let add = add(code, lookup);
    let fill = fill(code, add);
    let [new, with_one, with_many, with_array] = [SetCall::New, SetCall::WithObject, SetCall::WithObjects, SetCall::WithArray].map(|call| making(code, call, fill));
    let [init, count, any, all] = [SetCall::Init, SetCall::Count, SetCall::Any, SetCall::All].map(|call| code.ask(Call::Set(call)));
    let [contains, member] = [true, false].map(|truth| asked(code, lookup, truth));
    let remove = remove(code, lookup, releasing.release);
    let remove_all = removing(code, Collection::RemoveAll, releasing.release);
    let dealloc = ending(code, releasing);
    let equal = equal(code, lookup);
    let enumerated = enumerate(code);
    let same = identical(code);
    let methods = |list: &[(&[u8], u64)]| list.iter().map(|(name, at)| (name.to_vec(), *at)).collect();
    Tables {
        set: methods(&[(b"init", init), (b"initWithCapacity:", init), (b"count", count), (b"containsObject:", contains), (b"member:", member), (b"anyObject", any), (b"allObjects", all), (b"isEqualToSet:", equal), (b"enumerateObjectsUsingBlock:", enumerated), (b"isEqual:", same), (b"dealloc", dealloc)]),
        set_class: methods(&[(b"set", new), (b"setWithCapacity:", new), (b"setWithObject:", with_one), (b"setWithObjects:", with_many), (b"setWithArray:", with_array)]),
        mutable_set: methods(&[(b"addObject:", add), (b"removeObject:", remove), (b"removeAllObjects", remove_all)]),
        same,
    }
}
