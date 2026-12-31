//! プロセスの xaudio2_9 の状態。

use kome::{Instant, ObjectId, ThreadId};
use sake_host::{SoundFormat, SoundSpeed};
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::engine::Engine;
use crate::volume_meter::Meters;

/// ソース声がホストへ渡した音の控え。
#[derive(Debug, Save)]
pub struct Heard {
    /// 開いた流れの形式。
    pub open: Option<SoundFormat>,
    /// 流れの速さ。
    pub speed: SoundSpeed,
}

/// 一つの IXAudio2。
#[derive(Debug, Save)]
pub struct Instance {
    /// 参照の数 (IUnknown と共通)。
    pub refs: u32,
    /// IUnknown の番地。初めて求められた時に作る。
    pub unknown: Option<u32>,
    /// 声とエンジンの状態。
    pub engine: Engine,
    /// 鳴らすスレッド。主の声を作った時に作る。
    pub service: Option<ThreadId>,
    /// 拍の終わりを待つスレッドがあるか。
    pub awaited: bool,
    /// GetPerformanceData を前に尋ねた時刻 (作った直後は作った時刻)。
    pub asked: Instant,
    /// ソース声の流れ。
    pub heard: BTreeMap<u32, Heard>,
    /// どの版の IXAudio2 か。
    pub generation: Generation,
}

/// IXAudio2 の版。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Generation {
    /// 2.8 と 2.9 (XAudio2Create で作る)。
    Current,
    /// 2.7 (CoCreateInstance で作り、Initialize を呼んでから使う)。
    Legacy {
        /// Initialize を呼んだか。
        initialized: bool,
    },
}

/// 鳴らすスレッドの控え。
#[derive(Clone, Copy, Debug, Save)]
pub struct Service {
    /// 鳴らすエンジン。片付けたエンジンなら `None`。
    pub engine: Option<u32>,
    /// 起こす印。
    pub wake: ObjectId,
    /// 拍の終わりの印。
    pub rested: ObjectId,
}

/// プロセスの全てのエンジン。効果の列を作る途中の控え (`B`) は、列を組む層が持つ。
#[derive(Debug, Save)]
pub struct Xaudio2<B> {
    /// IXAudio2 の番地ごとのエンジン。
    pub engines: BTreeMap<u32, Instance>,
    /// IUnknown の番地から IXAudio2 の番地。
    pub unknowns: BTreeMap<u32, u32>,
    /// 声の番地からエンジンの IXAudio2 の番地。
    pub voices: BTreeMap<u32, u32>,
    /// 鳴らすスレッドごとの控え。
    pub services: BTreeMap<ThreadId, Service>,
    /// 拍の終わりを待っているスレッドの、待った後で行うこと。
    pub resting: BTreeMap<ThreadId, Resting>,
    /// 拍の終わりを待っている、作る途中の効果の列。
    pub building: BTreeMap<ThreadId, B>,
    /// 音量メーター。
    pub meters: Meters,
}

/// 拍の終わりを待った後で行うこと。
#[derive(Clone, Copy, Debug, Save)]
pub enum Resting {
    /// IXAudio2::Release。
    Release {
        /// エンジン。
        engine: u32,
    },
    /// IXAudio2::UnregisterForCallbacks。
    Unregister {
        /// エンジン。
        engine: u32,
        /// 受け手。
        listener: u32,
    },
    /// IXAudio2::StopEngine。
    Stop {
        /// エンジン。
        engine: u32,
    },
    /// IXAudio2Voice::DestroyVoice。
    Destroy {
        /// エンジン。
        engine: u32,
        /// 声。
        voice: u32,
    },
    /// 効果の列を外す。作る途中のものは [`Xaudio2::building`] にある。
    Chain {
        /// エンジン。
        engine: u32,
    },
}

impl<B> Default for Xaudio2<B> {
    fn default() -> Self {
        Xaudio2 {
            engines: BTreeMap::new(),
            unknowns: BTreeMap::new(),
            voices: BTreeMap::new(),
            services: BTreeMap::new(),
            resting: BTreeMap::new(),
            building: BTreeMap::new(),
            meters: Meters::default(),
        }
    }
}

impl<B> Xaudio2<B> {
    /// 終わったスレッドの、拍の終わりの待ちを忘れる。
    pub fn forget_wait(&mut self, thread: ThreadId) {
        self.resting.remove(&thread);
        self.building.remove(&thread);
    }

    /// エンジン `engine`。
    #[must_use]
    pub fn instance(&self, engine: u32) -> Option<&Instance> {
        self.engines.get(&engine)
    }

    /// エンジン `engine` を変えるために借りる。
    #[must_use]
    pub fn instance_mut(&mut self, engine: u32) -> Option<&mut Instance> {
        self.engines.get_mut(&engine)
    }
}

#[cfg(test)]
mod tests;
