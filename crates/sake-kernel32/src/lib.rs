//! kernel32 の関数のうち、実行の土台 ([`sake`]) が使わないもの。状態は持たず、土台の持つ kernel32 の状態 ([`sake::win::kernel32::Kernel32`]) を文脈から借りる。
//!
//! 土台が使うもの (仮想メモリ、例外、待ち、パイプ、子のプロセスなど) は `sake::win::kernel32` にある。依存の向きは、ここから土台への一方だけ。

#[cfg(flux)]
extern crate flux_core;

pub mod affinity;
pub mod apc;
pub mod child;
pub mod class;
pub mod clock;
pub mod close;
pub mod codepage;
pub mod copyex;
pub mod dynamic;
pub mod environ;
pub mod exception;
pub mod fiber;
pub mod file;
pub mod find;
pub mod fls;
pub mod folders;
pub mod fullpath;
pub mod heap;
pub mod identity;
pub mod inifile;
pub mod library;
pub mod link;
pub mod lock;
pub mod lockex;
pub mod look;
pub mod lstr;
pub mod manifest;
pub mod mapping;
pub mod marks;
pub mod memcounters;
pub mod mutex;
pub mod named;
pub mod names;
pub mod notice;
pub mod notify;
pub mod objects;
pub mod open;
pub mod overlapped;
mod park;
pub mod path;
pub mod pipe;
pub mod ports;
pub mod priority;
pub mod process;
pub mod relocate;
pub mod resupdate;
pub mod secured;
pub mod seek;
pub mod seh;
pub mod settings;
pub mod slots;
pub mod stat;
pub mod sync;
pub mod thread;
pub mod version;
pub mod wait;
pub mod waitable;
pub mod waitmany;
pub mod whom;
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
pub mod sakecrt;
mod signalwait;
mod steps;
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

sake::win::leaf::leaf!(Kernel32, hooks steps::HOOKS);

/// この crate の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &affinity::APIS,
    &apc::APIS,
    &atoms::APIS,
    &badptr::APIS,
    &calendar::APIS,
    &cancelio::APIS,
    &child::APIS,
    &class::APIS,
    &clock::APIS,
    &close::APIS,
    &codepage::APIS,
    &codepage::valid::APIS,
    &compare::APIS,
    &conio::APIS,
    &console::APIS,
    &copyex::APIS,
    &ctype::APIS,
    &dateform::APIS,
    &debug::APIS,
    &dosname::APIS,
    &dostime::APIS,
    &duplicate::APIS,
    &dynamic::APIS,
    &enumres::APIS,
    &environ::APIS,
    &event::APIS,
    &exception::APIS,
    &fiber::APIS,
    &file::APIS,
    &finalpath::APIS,
    &find::APIS,
    &findres::APIS,
    &fls::APIS,
    &folders::APIS,
    &folders::system::APIS,
    &folders::wide::APIS,
    &fullpath::APIS,
    &global::APIS,
    &heap::APIS,
    &heap::information::APIS,
    &hfile::APIS,
    &identity::APIS,
    &inifile::APIS,
    &interlocked::APIS,
    &interlocked::slist::APIS,
    &language::APIS,
    &library::APIS,
    &link::APIS,
    &localeid::APIS,
    &localename::APIS,
    &lock::APIS,
    &lockex::APIS,
    &longname::APIS,
    &look::APIS,
    &lookup::APIS,
    &lstr::APIS,
    &machine::APIS,
    &mapping::APIS,
    &marks::APIS,
    &memcounters::APIS,
    &memory::APIS,
    &memstatus::APIS,
    &message::APIS,
    &muldiv::APIS,
    &mutex::APIS,
    &names::APIS,
    &nls::APIS,
    &notify::APIS,
    &open::APIS,
    &openfile::APIS,
    &ordinal::APIS,
    &othermem::APIS,
    &overlapped::APIS,
    &pipe::APIS,
    &pipe::control::APIS,
    &pipe::named::APIS,
    &pipe::waits::APIS,
    &pointer::APIS,
    &ports::APIS,
    &priority::APIS,
    &process::APIS,
    &processor::APIS,
    &processor::numa::APIS,
    &processor::topology::APIS,
    &relocate::APIS,
    &relocate::ex::APIS,
    &resupdate::APIS,
    &seek::APIS,
    &semaphore::APIS,
    &settings::APIS,
    &signalwait::APIS,
    &slots::APIS,
    &stat::APIS,
    &suspend::APIS,
    &sync::APIS,
    &tempname::APIS,
    &terminate::APIS,
    &thread::APIS,
    &threading::APIS,
    &threadname::APIS,
    &times::APIS,
    &toolhelp::APIS,
    &session::APIS,
    &toolhelp::modules::APIS,
    &verify::APIS,
    &version::APIS,
    &volume::APIS,
    &volume::drivetype::APIS,
    &volume::information::APIS,
    &wait::APIS,
    &waitable::APIS,
    &waitmany::APIS,
    &zone::APIS,
];

/// ゲストのメモリだけに触る処理の関数の借りる状態。
fn memory_of<'a>(ctx: &'a mut sake::win::ctx::Ctx<'_, '_, sake::win::kernel32::Kernel32>) -> sake::win::step::Guest<'a> {
    let process = ctx.process();
    sake::win::step::Guest::new(ctx.env(), process)
}
