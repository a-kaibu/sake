//! スレッドの記録は Records の private な欄で、その操作だけが変える (レビュー c874c9f §3.3)。
//!
//! スレッドの作成・終了・ハンドルの開け閉めで一緒に整合させる表 (記録、次に渡す ID、取りやめた
//! スレッド) を、個々の API が直に触れないようにする。欄が private なら他の module からの書き換えは
//! コンパイルで拒まれる。ここでは、欄を公開に戻すことと、同じ表を Windows に置き直すことを拒む。

use crate::{Repo, Report};

/// 規則の説明。
pub(crate) const ABOUT: &str = "スレッドの記録・次の ID・取りやめたスレッドは win/records.rs の Records の private な欄に置き、Windows に直に置かない";
/// 記録の型。
const RECORDS_RS: &str = "crates/sake/src/win/records.rs";
/// Windows の状態。
const MOD_RS: &str = "crates/sake/src/win/mod.rs";
/// 記録の型の名前。
const TYPES: [&str; 2] = ["Records", "Record"];
/// Records の他に置いてはいけない、記録の表の欄。
const TABLES: [&str; 3] = ["next_thread_id", "discarded", "thread_records"];

/// 記録の型の欄が private で、Windows が記録の表を直に持たないことを確かめる。
pub fn private_records(repo: &Repo, report: &mut Report) {
    let mut seen = 0usize;
    if let Ok(file) = report.parsed(repo.text(RECORDS_RS)) {
        for item in &file.items {
            if let syn::Item::Struct(item) = item
                && TYPES.iter().any(|name| item.ident == name)
            {
                seen = seen.saturating_add(1);
                for field in &item.fields {
                    if !matches!(field.vis, syn::Visibility::Inherited) {
                        let line = syn::spanned::Spanned::span(field).start().line;
                        report.add(RECORDS_RS, line, format!("{} の欄を公開している (記録は Records の操作だけが変える)", item.ident));
                    }
                }
            }
        }
    }
    if seen != TYPES.len() {
        report.add(RECORDS_RS, 1, "スレッドの記録の型 (Records と Record) が無い");
    }
    if let Ok(file) = report.parsed(repo.text(MOD_RS)) {
        for item in &file.items {
            if let syn::Item::Struct(item) = item {
                if item.ident == "ThreadRecord" {
                    report.add(MOD_RS, syn::spanned::Spanned::span(item).start().line, "スレッドの記録を win/records.rs の外に置いている");
                }
                if item.ident == "Windows" {
                    for field in &item.fields {
                        if let Some(name) = &field.ident
                            && TABLES.iter().any(|table| name == table)
                        {
                            let line = syn::spanned::Spanned::span(field).start().line;
                            report.add(MOD_RS, line, format!("Windows に記録の表 {name} を直に置いている (Records に置く)"));
                        }
                    }
                }
            }
        }
    }
}

/// 自己試験: 記録の欄を公開する。
pub(crate) fn public_field(repo: &mut Repo) {
    repo.edit(RECORDS_RS, |text| text.replacen("    by_id: BTreeMap<u32, Record<T, O>>,", "    pub(super) by_id: BTreeMap<u32, Record<T, O>>,", 1));
}

/// 自己試験: Windows に次の ID を直に置き直す。
pub(crate) fn id_in_windows(repo: &mut Repo) {
    repo.edit(MOD_RS, |text| {
        text.replacen("    records: records::Records<ThreadId, ObjectId>,\n", "    records: records::Records<ThreadId, ObjectId>,\n    next_thread_id: u32,\n", 1)
            .replacen("            records: records::Records::new(MAIN_THREAD_ID),\n", "            records: records::Records::new(MAIN_THREAD_ID),\n            next_thread_id: 0,\n", 1)
    });
}

/// 自己試験: 記録の型を mod.rs に戻す。
pub(crate) fn record_outside(repo: &mut Repo) {
    repo.append(MOD_RS, "struct ThreadRecord {\n    handles: u32,\n}");
}
