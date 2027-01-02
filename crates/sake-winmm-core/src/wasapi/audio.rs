//! 音の終端と WASAPI の状態: COM の物の参照の表、クライアントの流れ、知らせのスレッド。

use kome::{ObjectId, Resource, ThreadId};
use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;
use std::collections::VecDeque;
use sake_winapi::step::Halt;

use super::beat::Beat;
use super::calls::listeners::Notification;
use sake_winapi::portable::InterfaceAt;
use super::endpoint::Volume;
use super::objects::{Face, Thing};
use super::stream::Stream;
use super::stream::volume::Master;

/// 参照の数を数える物の表 (区画の番地から、参照の数と種類へ)。区画を作る・空けるのは呼ぶ側。
#[derive(Debug, Default, Save)]
pub struct Table {
    /// 区画の番地から、参照の数と種類へ。
    held: BTreeMap<u32, (u32, Thing)>,
}

/// 表に無い物。
const MISSING: Halt = Halt::Broken(Broken::State("参照を数えるオブジェクトが無い"));

impl Table {
    /// `address` の物の種類。
    ///
    /// # 契約
    /// - 後: 覚えた種類、無ければ `None` @test(prop_the_table_counts_references)
    #[must_use]
    pub fn value(&self, address: u32) -> Option<Thing> {
        self.held.get(&address).map(|(_, thing)| *thing)
    }

    /// 区画 `address` の新しい物を参照 1 で覚える。
    ///
    /// # 契約
    /// - 後: 参照は 1 @test(prop_the_table_counts_references)
    pub fn insert(&mut self, address: u32, thing: Thing) {
        self.held.insert(address, (1, thing));
    }

    /// 種類を `thing` に置き換える (参照の数は変えない)。
    ///
    /// # 契約
    /// - 後: 種類が変わる @test(prop_the_table_counts_references)
    ///
    /// # Errors
    ///
    /// 表に無ければ [`Halt::Broken`]。
    pub fn put(&mut self, address: u32, thing: Thing) -> Result<(), Halt> {
        let (_, old) = self.held.get_mut(&address).ok_or(MISSING)?;
        *old = thing;
        Ok(())
    }

    /// 参照を一つ増やして、増やした後の数。
    ///
    /// # 契約
    /// - 後: 一つ多い @test(prop_the_table_counts_references)
    ///
    /// # Errors
    ///
    /// 表に無ければ [`Halt::Broken`]、数があふれれば [`Halt::Exhausted`]。
    pub fn add(&mut self, address: u32) -> Result<u32, Halt> {
        let (refs, _) = self.held.get_mut(&address).ok_or(MISSING)?;
        *refs = refs.checked_add(1).ok_or(Halt::Exhausted(Resource::Objects))?;
        Ok(*refs)
    }

    /// 参照を一つ減らし、0 になったら表から外す。残りの数と、外した物の種類。
    ///
    /// # 契約
    /// - 後: 一つ少なく、0 なら外れる @test(prop_the_table_counts_references)
    ///
    /// # Errors
    ///
    /// 表に無ければ [`Halt::Broken`]。
    pub fn release(&mut self, address: u32) -> Result<(u32, Option<Thing>), Halt> {
        let (refs, thing) = self.held.get_mut(&address).ok_or(MISSING)?;
        let left = refs.checked_sub(1).ok_or(Halt::Broken(Broken::State("参照の数が 0 のオブジェクト")))?;
        *refs = left;
        if left == 0 {
            let thing = *thing;
            self.held.remove(&address);
            return Ok((0, Some(thing)));
        }
        Ok((left, None))
    }
}

/// SetClientProperties で据えた性質。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Chosen {
    /// AUDIO_STREAM_CATEGORY。
    pub category: u32,
    /// AUDCLNT_STREAMOPTIONS。
    pub options: u32,
}

/// 一つのクライアントの知らせのスレッド。
#[derive(Debug, Save)]
pub struct Pacer {
    /// クライアントの主なポインタ。手放した後は `None`。
    pub client: Option<u32>,
    /// アプリのイベント (参照を持つ)。
    pub event: ObjectId,
    /// スレッドを起こす印。
    pub wake: ObjectId,
    /// 知らせる時刻。
    pub beat: Beat,
}

impl Pacer {
    /// クライアント `client` の知らせか。
    ///
    /// # 契約
    /// - 後: 手放していなければ同じ番地 @test(prop_a_pacer_serves_its_client)
    #[must_use]
    pub fn serves(&self, client: u32) -> bool {
        self.client == Some(client)
    }
}

/// 出力の終端 (仮想の装置一つ) の音量と、その通知。
#[derive(Debug, Default, Save)]
pub struct Speaker {
    /// 音量。
    pub volume: Volume,
    /// 通知の登録 (登録の順、同じ相手を何度でも)。
    pub listeners: Vec<Listener>,
    /// まだ届けていない知らせ。知らせるのは変えた時から [`DELIVERY`] の後。
    pub pending: VecDeque<Notification>,
    /// 知らせを届けるスレッド。
    pub notifier: Option<Notifier>,
    /// 一度だけ最後のエラーを 0 にする所のうち、通った所。
    pub cleared: u8,
}

/// 通知の登録一つ: 登録した音量の物と、呼ぶ相手。物が消えると登録も消える。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Listener {
    /// 登録した音量の物。
    pub object: u32,
    /// 呼ぶ相手。
    pub listener: InterfaceAt,
}

/// 知らせを届けるスレッドと、起こす印。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Notifier {
    /// スレッド。
    pub thread: ThreadId,
    /// 起こす印。
    pub wake: ObjectId,
}

/// 音の終端のオブジェクトの全て。
#[derive(Debug, Default, Save)]
pub struct Audio {
    /// 主なポインタからオブジェクトへ。
    pub things: Table,
    /// もう一つのポインタから主なポインタへ。
    pub seconds: BTreeMap<u32, (u32, Face)>,
    /// クライアントから、SetClientProperties で据えた性質へ (据えていないものは無い)。
    pub chosen: BTreeMap<u32, Chosen>,
    /// セッションの GUID から、その音量へ (変えていないものは無い)。
    pub sessions: BTreeMap<[u8; 16], Master>,
    /// IAudioClock を尋ねたことがあるか。
    pub clocked: bool,
    /// ISimpleAudioVolume を作ったことがあるか。
    pub leveled: bool,
    /// クライアントから、用意した流れへ。
    pub streams: BTreeMap<u32, Stream>,
    /// 知らせのスレッドから、その知らせへ。
    pub pacers: BTreeMap<ThreadId, Pacer>,
    /// プロセスに一つの、終端を列挙する物。
    pub enumerator: Option<u32>,
    /// 混ぜる形式を尋ねたことがあるか。
    pub mixed: bool,
    /// 流れを用意したことがあるか。
    pub prepared: bool,
    /// 区画を貸したままの Reset を断ったことがあるか。
    pub pending: bool,
    /// 出力の終端の音量。
    pub speaker: Speaker,
}

impl Audio {
    /// `thread` が知らせのスレッドか。
    ///
    /// # 契約
    /// - 後: 知らせの表にある @test(prop_a_pacer_serves_its_client)
    #[must_use]
    pub fn paces(&self, thread: ThreadId) -> bool {
        self.pacers.contains_key(&thread)
    }

    /// `thread` が音量の通知のスレッドか。
    ///
    /// # 契約
    /// - 後: 通知のスレッドの番号と同じ @test(prop_a_pacer_serves_its_client)
    #[must_use]
    pub fn notifies(&self, thread: ThreadId) -> bool {
        self.speaker.notifier.is_some_and(|notifier| notifier.thread == thread)
    }
}

#[cfg(test)]
mod tests;
