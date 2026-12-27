//! kernel32 の関数のうち、実行の土台 ([`sake`]) が使わないもの。状態は持たず、土台の持つ kernel32 の状態 ([`sake::win::kernel32::Kernel32`]) を文脈から借りる。
//!
//! 土台が使うもの (仮想メモリ、例外、待ち、パイプ、子のプロセスなど) は `sake::win::kernel32` にある。依存の向きは、ここから土台への一方だけ。

#[cfg(flux)]
extern crate flux_core;

pub mod atoms;
mod badptr;
mod calendar;
mod cancelio;
pub mod compare;
mod conio;
mod console;
mod ctype;
mod dateform;
mod debug;
mod dosname;
mod dostime;
mod duplicate;
mod enumres;
mod event;
mod finalpath;
pub mod findres;
pub mod global;
mod hfile;
mod interlocked;
pub mod language;
mod localeid;
pub mod localename;
mod longname;
pub mod lookup;
mod machine;
pub use machine::NAME as COMPUTER_NAME;
mod memory;
pub mod memstatus;
mod message;
mod muldiv;
mod nls;
mod nls_table;
mod openfile;
mod ordinal;
mod othermem;
pub mod output;
mod pointer;
mod processor;
pub mod resname;
mod semaphore;
pub mod shellfile;
mod signalwait;
pub mod sortkey;
mod suspend;
mod tempname;
mod terminate;
mod threading;
mod threadname;
mod session;
mod times;
mod toolhelp;
mod verify;
mod volume;
mod zone;

sake::win::leaf::leaf!(Kernel32);

/// この crate の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &atoms::APIS,
    &badptr::APIS,
    &calendar::APIS,
    &cancelio::APIS,
    &compare::APIS,
    &conio::APIS,
    &console::APIS,
    &ctype::APIS,
    &dateform::APIS,
    &debug::APIS,
    &dosname::APIS,
    &dostime::APIS,
    &duplicate::APIS,
    &enumres::APIS,
    &event::APIS,
    &finalpath::APIS,
    &findres::APIS,
    &global::APIS,
    &hfile::APIS,
    &interlocked::APIS,
    &interlocked::slist::APIS,
    &language::APIS,
    &localeid::APIS,
    &localename::APIS,
    &longname::APIS,
    &lookup::APIS,
    &machine::APIS,
    &memory::APIS,
    &memstatus::APIS,
    &message::APIS,
    &muldiv::APIS,
    &nls::APIS,
    &openfile::APIS,
    &ordinal::APIS,
    &othermem::APIS,
    &pointer::APIS,
    &processor::APIS,
    &processor::numa::APIS,
    &processor::topology::APIS,
    &semaphore::APIS,
    &signalwait::APIS,
    &suspend::APIS,
    &tempname::APIS,
    &terminate::APIS,
    &threading::APIS,
    &threadname::APIS,
    &times::APIS,
    &toolhelp::APIS,
    &session::APIS,
    &toolhelp::modules::APIS,
    &verify::APIS,
    &volume::APIS,
    &volume::drivetype::APIS,
    &volume::information::APIS,
    &zone::APIS,
];
