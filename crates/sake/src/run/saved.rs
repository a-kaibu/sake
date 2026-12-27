//! 実行の全体の保存と読み込み。
//!
//! 保存できるのは [`Runtime::pump`] が返った所、つまり実行権を貸していない所で、ゲストから見ればどの命令の途中でもよい
//! (ウィンドウの手続きの中でも、終わっていない読み書きの途中でも)。ホストの物 (開いたファイル、進んでいる転送、音の流れ、画面) は保存に入らないので、
//! 読んだ側のホストで開き直し、もう一度出す。ゲストが書いたファイルの中身は巻き戻さない。

use kome::{Instant, InstanceId, Kernel};
use sake_font::sysface::MachineFonts;
use sake_save::{Nested, Save, read, write};
use sha2::{Digest, Sha256};

use super::flight::InFlight;
use super::state::State;
use super::{Delivery, Executor, MachineFont, Runtime, observe};
use crate::host::{Create, FoldedPath, Host, OpenHow, Reopened, Resume, StorageError, Ticket};
use crate::mem::{Backings, RestoreError, SavedBackings};
use crate::svc::files::Held;
use crate::win::Windows;
use crate::win::leaf::Leaves;

/// 書いたビルドを名乗る保存。欄は並びの順だけで書くので、同じビルドだけが読む。
#[derive(Save)]
struct Stamped<L> {
    /// 書いたビルド ([`Leaves::build`])。
    build: String,
    whole: Nested<Whole<L>>,
}

/// 実行の全体。中の並びは、読むのに要る物 (前の物を読んでから用意する表) が違うので、別々の保存にする。
#[derive(Save)]
struct Whole<L> {
    /// 保存した実行の識別と時刻。
    instance: InstanceId,
    at: Instant,
    /// 機械のフォントの、ファイルの名前と中身の SHA-256。
    fonts: Vec<(String, [u8; 32])>,
    /// 開いているファイル。
    files: Vec<Held>,
    /// kome の状態 ([`Kernel::save`])。
    kernel: Vec<u8>,
    /// ゲストのメモリの内容。
    memory: SavedBackings,
    /// 互換層の状態 ([`Windows`])。
    windows: Nested<Windows>,
    /// 葉の DLL の状態。
    leaves: Nested<L>,
    /// 実行統括の状態 ([`State`])。
    state: Nested<State>,
}

/// 保存できない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsaved {
    /// 取り出していない出力がある ([`crate::session::Session::output`] で全て取り出してから保存する)。
    Outputs,
    /// kome が拒んだ。
    Kernel(kome::Error),
    /// ゲストのメモリを読めない。
    Memory,
}

/// 保存を開けない理由。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unopened {
    /// 保存の形でない。
    State(sake_save::LoadError),
    /// 別のビルドが書いた保存 (書いたビルドの識別)。
    Build(String),
    /// kome の状態を読めない。
    Kernel(kome::LoadError),
    /// ゲストのメモリを戻せない。
    Memory(RestoreError),
    /// 保存したときの機械のフォントが無いか、中身が違う (ファイルの名前)。
    Font(String),
    /// 渡した機械のフォントを読めない。
    Fonts(crate::end::End),
    /// 開いていたファイルを開き直せない。
    File(FoldedPath, StorageError),
    /// 進んでいる転送が、kome の状態と組になっていない。
    Transfers,
}

impl From<sake_save::LoadError> for Unopened {
    fn from(error: sake_save::LoadError) -> Unopened {
        Unopened::State(error)
    }
}

/// このビルドが書いた保存の中身。
fn unstamped<L: Leaves + Save + Default>(saved: &[u8]) -> Result<Whole<L>, Unopened> {
    let Stamped { build, whole } = read::<Stamped<L>>(saved)?;
    if build == L::default().build() { Ok(whole.read_with(&[])?) } else { Err(Unopened::Build(build)) }
}

/// 中身の SHA-256。
fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// 保存から読んだ、ホストの他の全て。
struct Parts<L> {
    kernel: Kernel,
    keeper: kome::Timekeeper,
    memory: SavedBackings,
    win: Windows,
    leaves: L,
    state: State,
}

impl<H: Host, X: Executor, L: Leaves + Save> Runtime<H, X, L> {
    /// 実行の全体を保存する。
    ///
    /// # 契約
    /// - 拒む: 取り出していない出力があれば `Outputs`、kome が拒めば `Kernel`、メモリを読めなければ `Memory` @test(sake::saves waiting_outputs_are_taken_first)
    /// - 後: [`Runtime::open`] が同じ実行の続きにするバイト列 @test(sake::saves a_program_goes_on_in_another_host)
    pub(crate) fn save(&mut self, win: &Windows) -> Result<Vec<u8>, Unsaved> {
        if !self.held.is_empty() || !self.outputs.is_empty() {
            return Err(Unsaved::Outputs);
        }
        let kernel = self.kernel.save().map_err(Unsaved::Kernel)?.as_bytes().to_vec();
        let memory = self.backings.saved(&self.region).ok_or(Unsaved::Memory)?;
        let whole = Whole {
            instance: self.kernel.instance(),
            at: self.host.now(),
            fonts: self.leaves.gui().machine_fonts().iter().filter_map(|font| Some((font.machine.clone()?, digest(&font.bytes)))).collect(),
            files: win.held_files().collect(),
            kernel,
            memory,
            windows: Nested::new(win),
            leaves: Nested::new(&self.leaves),
            state: Nested::new(&self.state),
        };
        Ok(write(&Stamped { build: self.leaves.build().to_owned(), whole: Nested::new(&whole) }))
    }
}

impl<H: Host + Resume, X: Executor, L: Leaves + Save + Default> Runtime<H, X, L> {
    /// 保存 `saved` の実行を、ホスト `host` と実行器 `executor` で続ける。`fonts` は、保存した実行に添えたものと同じ機械のフォント。
    ///
    /// # 契約
    /// - 拒む: 別のビルドの保存か、保存を読めないか、フォントが違うか、ファイルを開き直せなければ、その理由とホスト @test(sake::saves a_missing_file_or_font_refuses_the_save)
    /// - 後: 保存したときの続きから始まる実行。進んでいた転送を出し直し、続いている音と部品と画面を出力にする @test(sake::saves a_program_goes_on_in_another_host)
    /// - 失敗: 開き直したファイルを全て閉じる @test(sake::saves a_missing_file_or_font_refuses_the_save)
    /// - 順序: ファイルを開いてから、その識別を引いて状態を読む
    pub(crate) fn open(mut host: H, mut executor: X, saved: &[u8], fonts: &[MachineFont<'_>], delivery: Delivery) -> Result<(Runtime<H, X, L>, Windows), (Unopened, H)> {
        let whole = match unstamped::<L>(saved) {
            Ok(whole) => whole,
            Err(error) => return Err((error, host)),
        };
        let fonts = match supplied(&whole, fonts) {
            Ok(fonts) => fonts,
            Err(error) => return Err((error, host)),
        };
        let instance = host.resume(whole.instance, whole.at);
        let mut files = Reopened::default();
        let mut region = executor.begin();
        let opened = reopen(&mut host, &whole.files, &mut files)
            .and_then(|()| parts::<L>(whole, instance, &fonts, &files))
            .and_then(|Parts { mut kernel, keeper, memory, win, leaves, state }| {
                let capacity = kernel.limits().backing_bytes();
                let backings = Backings::restored(&mut kernel, &mut region, capacity, memory).map_err(Unopened::Memory)?;
                Ok((kernel, keeper, backings, win, leaves, state))
            });
        let (kernel, keeper, backings, win, leaves, state) = match opened {
            Ok(opened) => opened,
            Err(error) => {
                for token in files.0.into_values() {
                    host.close(token);
                }
                return Err((error, host));
            }
        };
        let outputs = state.standing.again(kernel.now());
        let mut runtime = Runtime {
            kernel,
            keeper,
            instance,
            backings,
            region,
            host,
            executor,
            leaves,
            state,
            outputs,
            held: std::collections::VecDeque::new(),
            delivery,
            images: Vec::new(),
            observed: observe::Observed::default(),
        };
        let (mut env, mut loans) = runtime.lent_env();
        loans.gui().show_again(&mut env);
        runtime.flush();
        runtime.submit_again();
        Ok((runtime, win))
    }

    /// 進んでいた転送の残りを、もう一度ホストへ出す。取消を求めていたものは、出してから取消を求める。
    fn submit_again(&mut self) {
        let now = self.host.now();
        for (&io, entry) in &mut self.state.in_flight {
            let Some(rest) = entry.rest() else { continue };
            entry.part = entry.part.saturating_add(1);
            self.host.submit(Ticket { io, part: entry.part }, rest, now);
            if entry.cancel {
                self.host.cancel(io, now);
            }
        }
    }
}

/// 渡された機械のフォント `fonts` のうち、保存 `whole` が使うもの。
fn supplied<L>(whole: &Whole<L>, fonts: &[MachineFont<'_>]) -> Result<MachineFonts, Unopened> {
    let files = crate::win::gui::machine_fonts(fonts).map_err(Unopened::Fonts)?;
    for (name, wanted) in &whole.fonts {
        if !files.iter().any(|file| file.machine.as_ref() == Some(name) && digest(&file.bytes) == *wanted) {
            return Err(Unopened::Font(name.clone()));
        }
    }
    Ok(MachineFonts(files))
}

/// 開いていたファイルを `host` で開き直し、識別の対応を `files` に足す。失敗しても、開いた分は `files` にある。
fn reopen<H: Host>(host: &mut H, held: &[Held], files: &mut Reopened) -> Result<(), Unopened> {
    for Held { token, path, read, write } in held {
        let how = OpenHow { read: *read, write: *write, create: Create::Never, truncate: false };
        let opened = host.open(&path.clone().into_path(), how).map_err(|error| Unopened::File(path.clone(), error))?;
        files.0.insert(*token, opened.file);
    }
    Ok(())
}

/// 保存 `whole` の、ホストに触らずに読める全て。
fn parts<L: Leaves + Save + Default>(whole: Whole<L>, instance: InstanceId, fonts: &MachineFonts, files: &Reopened) -> Result<Parts<L>, Unopened> {
    let shelf = L::default().shelf();
    let tables: [&dyn core::any::Any; 3] = [&shelf, fonts, files];
    let (kernel, keeper) = Kernel::load(&whole.kernel, instance).map_err(Unopened::Kernel)?;
    let win = whole.windows.read_with(&tables)?;
    let leaves = whole.leaves.read_with(&tables)?;
    let state = whole.state.read_with(&tables)?;
    let paired = kernel.unanswered_ios().count() == state.in_flight.len() && kernel.unanswered_ios().all(|io| state.in_flight.get(&io).is_some_and(|entry| InFlight::rest(entry).is_some()));
    if !paired {
        return Err(Unopened::Transfers);
    }
    Ok(Parts { kernel, keeper, memory: whole.memory, win, leaves, state })
}
