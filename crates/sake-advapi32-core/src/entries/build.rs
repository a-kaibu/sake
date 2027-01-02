//! TRUSTEE と EXPLICIT_ACCESS を組み立てる advapi32 の `BuildTrusteeWith*`・`BuildExplicitAccessWithName*`。
//!
//! どれも欄を書くだけで、持ち主の名前や SID は読まない。A と W は同じ形の構造体を書くので、処理は一つ。

#[cfg(test)]
mod tests;

use sake_winapi::args::{Handle, Number};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ExplicitAccessAt, TrusteeAt};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

/// TrusteeForm。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// TRUSTEE_IS_SID。
    Sid,
    /// TRUSTEE_IS_NAME。
    Name,
}

/// TRUSTEE の、番地の幅ごとの欄 (場所と中身)。MultipleTrustee は NULL、操作と種類は 0 で、x64 の詰め物には書かない。
///
/// # 契約
/// - 後: [`super::Explicit::read`] の読む欄の場所に、`form` と `name` が置かれる @test(prop_a_built_trustee_reads_back)
#[must_use]
pub fn trustee_fields(form: Form, name: Va, width: Word) -> Vec<(u32, Vec<u8>)> {
    let size = if width.is_wide() { 8 } else { 4 };
    let pointer = |value: u32| u64::from(value).to_le_bytes().into_iter().take(size).collect::<Vec<u8>>();
    let form = match form {
        Form::Sid => 0_u32,
        Form::Name => 1,
    };
    let (operation, named) = if width.is_wide() { (8, 24) } else { (4, 16) };
    let words = [0_u32, form, 0].into_iter().flat_map(u32::to_le_bytes).collect();
    vec![(0, pointer(0)), (operation, words), (named, pointer(name.get()))]
}

/// `base` からの欄を書く。
fn put(guest: &mut Guest<'_>, base: Va, fields: Vec<(u32, Vec<u8>)>) -> Result<(), Halt> {
    for (offset, bytes) in fields {
        guest.write(Va::new(base.get().wrapping_add(offset)), &bytes)?;
    }
    Ok(())
}

/// `BuildTrusteeWithSidA`・`W(受け取り先, SID)`。
///
/// # 契約
/// - 後: [`trustee_fields`] の SID の形を書く @test(prop_a_built_trustee_reads_back) @test(sake::guests trustee::the_default_host_matches_windows)
///
/// # Errors
/// 書けない番地。
pub fn build_trustee_with_sid(mut guest: Guest<'_>, (trustee, sid): (TrusteeAt, Handle)) -> Result<Answer, Halt> {
    put(&mut guest, trustee.at(), trustee_fields(Form::Sid, Va::new(sid.0), trustee.width()))?;
    Ok(Answer::new(0))
}

/// `BuildTrusteeWithNameA`・`W(受け取り先, 名前)`。
///
/// # 契約
/// - 後: [`trustee_fields`] の名前の形を書く @test(prop_a_built_trustee_reads_back) @test(sake::guests trustee::the_default_host_matches_windows)
///
/// # Errors
/// 書けない番地。
pub fn build_trustee_with_name(mut guest: Guest<'_>, (trustee, name): (TrusteeAt, Va)) -> Result<Answer, Halt> {
    put(&mut guest, trustee.at(), trustee_fields(Form::Name, name, trustee.width()))?;
    Ok(Answer::new(0))
}

/// `BuildExplicitAccessWithNameA`・`W(受け取り先, 名前, 権利, 仕方, 継承)`。
///
/// # 契約
/// - 後: 権利・仕方・継承の 3 語と、その後の名前の形の TRUSTEE を書く @test(prop_a_built_entry_reads_back) @test(sake::guests trustee::the_default_host_matches_windows)
///
/// # Errors
/// 書けない番地。
pub fn build_explicit_access_with_name(
    mut guest: Guest<'_>,
    (explicit, name, Number(mask), Number(mode), Number(inheritance)): (ExplicitAccessAt, Va, Number, Number, Number),
) -> Result<Answer, Halt> {
    let head = [mask, mode, inheritance].into_iter().flat_map(u32::to_le_bytes).collect();
    put(&mut guest, explicit.at(), vec![(0, head)])?;
    let trustee = Va::new(explicit.at().get().wrapping_add(if explicit.width().is_wide() { 16 } else { 12 }));
    put(&mut guest, trustee, trustee_fields(Form::Name, name, explicit.width()))?;
    Ok(Answer::new(0))
}
