//! kernel32 の関数のうち、実行の土台 ([`sake`]) が使わないもの。状態は持たず、土台の持つ kernel32 の状態 ([`sake::win::kernel32::Kernel32`]) を文脈から借りる。
//!
//! 土台が使うもの (仮想メモリ、例外、待ち、パイプ、子のプロセスなど) は `sake::win::kernel32` にある。依存の向きは、ここから土台への一方だけ。

#[cfg(flux)]
extern crate flux_core;

mod badptr;
mod calendar;
mod conio;
mod dateform;
mod dostime;
mod enumres;
mod event;
mod finalpath;
mod hfile;
mod interlocked;
mod longname;
mod machine;
mod memory;
mod muldiv;
mod openfile;
mod ordinal;
mod othermem;
mod pointer;
mod processor;
mod semaphore;
mod signalwait;
mod tempname;
mod verify;
mod volume;
mod zone;

sake::win::leaf::leaf!(Kernel32);

/// この crate の関数の表。src/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &badptr::APIS,
    &calendar::APIS,
    &conio::APIS,
    &dateform::APIS,
    &dostime::APIS,
    &enumres::APIS,
    &event::APIS,
    &finalpath::APIS,
    &hfile::APIS,
    &interlocked::APIS,
    &interlocked::slist::APIS,
    &longname::APIS,
    &machine::APIS,
    &memory::APIS,
    &muldiv::APIS,
    &openfile::APIS,
    &ordinal::APIS,
    &othermem::APIS,
    &pointer::APIS,
    &processor::APIS,
    &processor::numa::APIS,
    &processor::topology::APIS,
    &semaphore::APIS,
    &signalwait::APIS,
    &tempname::APIS,
    &verify::APIS,
    &volume::APIS,
    &volume::drivetype::APIS,
    &volume::information::APIS,
    &zone::APIS,
];
