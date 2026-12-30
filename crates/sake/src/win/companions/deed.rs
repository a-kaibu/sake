//! 読み込みの跡の種類。

use super::*;

/// DLL を読み込む動作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Deed {
    /// ウィンドウを作った。
    Window,
    /// ウィンドウを見せた。
    Show,
    /// COM を一本のスレッドのアパートメントで初期化した。
    SingleApartment,
    /// COM を複数のスレッドのアパートメントで初期化した。
    MultiApartment,
    /// DXGI の工場を作った。
    Factory,
    /// Direct3D 11 の装置を作った。
    Device,
    /// ソケットを作った。
    Socket,
    /// GetSystemMetrics か、同じ DLL を読み込む ImageList_Read (guest/deedmods.golden) か SystemParametersInfoA (guest/spimods.golden) を呼んだ。
    Metrics,
    /// RegisterDeviceNotificationW を呼んだ。
    Notice,
    /// 特別なフォルダのパスを尋ねた。
    FolderPath,
    /// 特別なフォルダの ID の並びを作った。
    FolderList,
    /// SHGetMalloc か、同じ DLL を読み込む DragAcceptFiles を呼んだ (guest/deedmods.golden)。
    ShellMalloc,
    /// CommandLineToArgvW を呼んだ。
    CommandLine,
    /// 利用者の名前を尋ねた。
    UserName,
    /// CoCreateGuid を呼んだ。
    Guid,
    /// WinHTTP で利用者のプロキシの設定を尋ねた。
    Proxy,
    /// waveOut・waveIn・mixer の装置の数を尋ねた。
    WaveDevices,
    /// joyGetPosEx を呼んだ。
    Joystick,
    /// 登録されたクラスを探した。
    ClassSearch,
    /// WMI の場所を探す物を作った (最後の CoUninitialize が降ろす)。
    WmiLocator,
    /// WMI の名前の空間へつないだ (最後の CoUninitialize が降ろす)。
    WmiConnection,
    /// AMSI を用意した (sake の機械にはマルウェア対策の提供者が登録されていない)。
    Antimalware,
    /// 音の終端を列挙する物を作った。
    SoundEnumerator,
    /// 音の終端のクライアントを作った。
    SoundClient,
    /// 音の終端の混ぜる形式を尋ねた。
    SoundMix,
    /// 音の終端のクライアントを用意した。
    SoundPrepare,
    /// 暗号のサービスの提供者を取った。
    CryptProvider,
    /// COM のクラスで DirectSound か DirectSound8 を作った (最後の CoUninitialize の後も残る)。
    SoundClass,
    /// COM のクラスでフィルタグラフを作った (最後の CoUninitialize の後に別のスレッドが降ろす)。
    GraphClass,
    /// DirectSoundCreate か DirectSoundCreate8 を呼んだ。
    SoundDevice,
    /// shlwapi の A の関数で文字列の字を歩いた (guest/delaymods.golden)。
    CharacterWalk,
    /// SHCreateMemStream を呼んだ (guest/delaymods.golden)。
    MemoryStream,
    /// GetFileTitle を空でない道筋で呼んだ (guest/delaymods.golden)。
    FileTitle,
    /// COM のクラスで WIC の工場を作った (プロセスの最後の CoUninitialize が降ろす)。
    ImagingClass,
    /// WIC で GIF のデコーダーを作った ([`Deed::ImagingClass`] と一緒に降りる)。
    ImagingGif,
    /// WIC で覚え書きの塊を渡した (降りない)。
    ImagingBlock,
    /// WIC で XMP の塊を渡したか、CMYK と他の形式の変換ができるかを尋ねた (windowscodecs も降りなくなる)。
    ImagingExtension,
    /// WIC で、`/` で始まらない名前を絵の覚え書きに尋ねた (windowscodecs も降りなくなる)。
    ImagingPhoto,
    /// WIC で CMYK と他の形式の間を変換した。
    ImagingInk,
    /// WIC のビットマップの画素を読んだ。
    ImagingBitmap,
    /// bcrypt の乱数の提供者を開いたか、既定の乱数を引いた (guest/bcryptrng.golden)。
    RandomProvider,
    /// COM のクラスで XAudio2 2.7 を作った (guest/loadx27.golden の読み込む集まりと同じ)。
    XaudioClass,
    /// 署名の合わないファイルを WinVerifyTrust で調べた (guest/wintrust.golden の after_plain の行)。
    TrustUnsigned,
    /// 署名の合うファイルを WinVerifyTrust で調べ、信頼できなかった (guest/wintrust.golden の after の行)。
    TrustSigned,
    /// 信頼できる署名のファイルを WinVerifyTrust で調べた (docs/measured/wintrust.md の信頼できる署名の節)。
    TrustAccepted,
    /// 何を読み込むかを測っていない、DLL を読み込む関数を呼んだ。
    Unmeasured,
    /// Common-Controls 6 の manifest のプロセスが、comctl32 を import せずにダイアログでそのクラスのコントロールを作った (guest/progcc6.golden の after)。
    ManifestClass,
}

impl Deed {
    /// 全ての動作。
    pub(super) const ALL: [Deed; 47] = [
        Deed::Window, Deed::Show, Deed::SingleApartment, Deed::MultiApartment, Deed::Factory, Deed::Device, Deed::Socket,
        Deed::Metrics, Deed::Notice, Deed::FolderPath, Deed::FolderList, Deed::ShellMalloc, Deed::CommandLine,
        Deed::UserName, Deed::Guid, Deed::Proxy, Deed::WaveDevices, Deed::Joystick, Deed::ClassSearch, Deed::WmiLocator, Deed::WmiConnection, Deed::Antimalware,
        Deed::SoundEnumerator, Deed::SoundClient, Deed::SoundMix, Deed::SoundPrepare, Deed::CryptProvider, Deed::SoundClass, Deed::GraphClass,
        Deed::SoundDevice, Deed::CharacterWalk, Deed::MemoryStream, Deed::FileTitle, Deed::ImagingClass, Deed::ImagingGif, Deed::ImagingBlock, Deed::ImagingExtension, Deed::ImagingPhoto, Deed::ImagingInk,
        Deed::ImagingBitmap, Deed::RandomProvider, Deed::XaudioClass, Deed::TrustUnsigned, Deed::TrustSigned, Deed::TrustAccepted, Deed::Unmeasured, Deed::ManifestClass,
    ];

    /// 動作の印のビット。
    ///
    /// # 契約
    /// - 後: 動作ごとに違う一つのビット @kani(companion_deeds)
    #[flux_rs::sig(fn(Deed) -> u64{v: v >= 1 && v <= 0x400000000000})]
    const fn bit(self) -> u64 {
        match self {
            Deed::Window => 1,
            Deed::Show => 2,
            Deed::SingleApartment => 4,
            Deed::MultiApartment => 8,
            Deed::Factory => 16,
            Deed::Device => 32,
            Deed::Socket => 64,
            Deed::Metrics => 0x80,
            Deed::Notice => 0x100,
            Deed::FolderPath => 0x200,
            Deed::FolderList => 0x400,
            Deed::ShellMalloc => 0x800,
            Deed::CommandLine => 0x1000,
            Deed::UserName => 0x2000,
            Deed::Guid => 0x4000,
            Deed::Proxy => 0x8000,
            Deed::WaveDevices => 0x10000,
            Deed::Joystick => 0x20000,
            Deed::Unmeasured => 0x40000,
            Deed::WmiLocator => 0x80000,
            Deed::WmiConnection => 0x10_0000,
            Deed::ClassSearch => 0x20_0000,
            Deed::Antimalware => 0x40_0000,
            Deed::SoundEnumerator => 0x80_0000,
            Deed::SoundClient => 0x100_0000,
            Deed::SoundMix => 0x200_0000,
            Deed::SoundPrepare => 0x400_0000,
            Deed::CryptProvider => 0x800_0000,
            Deed::SoundClass => 0x1000_0000,
            Deed::GraphClass => 0x2000_0000,
            Deed::SoundDevice => 0x4000_0000,
            Deed::CharacterWalk => 0x8000_0000,
            Deed::MemoryStream => 0x1_0000_0000,
            Deed::FileTitle => 0x2_0000_0000,
            Deed::ImagingClass => 0x4_0000_0000,
            Deed::ImagingGif => 0x8_0000_0000,
            Deed::ImagingBlock => 0x10_0000_0000,
            Deed::ImagingExtension => 0x20_0000_0000,
            Deed::ImagingPhoto => 0x40_0000_0000,
            Deed::ImagingInk => 0x80_0000_0000,
            Deed::ImagingBitmap => 0x100_0000_0000,
            Deed::RandomProvider => 0x200_0000_0000,
            Deed::XaudioClass => 0x400_0000_0000,
            Deed::TrustUnsigned => 0x800_0000_0000,
            Deed::TrustSigned => 0x1000_0000_0000,
            Deed::TrustAccepted => 0x2000_0000_0000,
            Deed::ManifestClass => 0x4000_0000_0000,
        }
    }
}

/// プロセスのした動作。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Deeds(pub(super) u64);

/// 表の行の、終わりに書いた動作の印 (書かなければ何もしていない)。
#[macro_export]
macro_rules! deeds {
    () => { $crate::win::companions::Deeds::NONE };
    ($deed:ident) => { $crate::win::companions::Deeds::of($crate::win::companions::Deed::$deed) };
}

pub use deeds;

impl Deeds {
    /// 何もしていない。
    pub const NONE: Deeds = Deeds(0);

    /// 動作 `deed` をしたと覚える。
    ///
    /// # 契約
    /// - 後: `deed` をしたことになり、他は変わらない @kani(companion_deeds)
    pub const fn mark(&mut self, deed: Deed) {
        self.join(Deeds::of(deed));
    }

    /// 動作 `deed` だけをした印。
    ///
    /// # 契約
    /// - 後: `deed` だけをしたことになる @kani(companion_deeds)
    #[must_use]
    pub const fn of(deed: Deed) -> Deeds {
        Deeds(deed.bit())
    }

    /// 最後の CoUninitialize がクラスのサーバを降ろした後の印。
    ///
    /// # 契約
    /// - 後: `known` なら WMI の場所を探す物と接続をしていないことになる。`known` でなければ、どちらかをしていたときだけ
    ///   [`Deed::Unmeasured`] をしたことになる。フィルタグラフを作っていたら、いつ降りるかが決まっていないので、作っていないことにして
    ///   [`Deed::Unmeasured`] をしたことにする。他は変わらない @kani(companion_deeds) @test(sake::guests wmimods::the_default_host_matches_windows)
    pub const fn unload_servers(&mut self, known: bool) {
        let servers = Deed::WmiLocator.bit() | Deed::WmiConnection.bit();
        if known {
            self.0 = Without { bits: self.0, mask: servers }.apply();
        } else if self.0 & servers != 0 {
            self.mark(Deed::Unmeasured);
        }
        if self.done(Deed::GraphClass) {
            self.0 = Without { bits: self.0, mask: Deed::GraphClass.bit() }.apply();
            self.mark(Deed::Unmeasured);
        }
    }

    /// プロセスの最後の CoUninitialize が、COM のクラスで載せた windowscodecs を降ろすか。降ろすなら、その印を外す。`named` は、windowscodecs が
    /// 名前か import でも読み込まれているか。
    ///
    /// # 契約
    /// - 後: 工場を作っていて、`named` でなく、windowscodecs に頼る DLL を読み込んでもいないときだけ真で、工場と GIF のデコーダーをしていないことに
    ///   なる。他は変わらない @kani(companion_codecs) @test(sake::guests wicmods::the_default_host_matches_windows) @test(sake::guests wicthread::the_default_host_matches_windows)
    pub const fn unload_codecs(&mut self, named: bool) -> bool {
        let held = named || self.done(Deed::ImagingExtension) || self.done(Deed::ImagingPhoto) || self.done(Deed::ImagingInk);
        let leaves = self.done(Deed::ImagingClass) && !held;
        if leaves {
            self.0 = Without { bits: self.0, mask: Deed::ImagingClass.bit() | Deed::ImagingGif.bit() }.apply();
        }
        leaves
    }

    /// `others` の動作を全てしたと覚える。
    ///
    /// # 契約
    /// - 後: `others` の動作もしたことになり、他は変わらない @kani(companion_deeds)
    pub(in crate::win) const fn join(&mut self, others: Deeds) {
        self.0 |= others.0;
    }

    /// 動作 `deed` をしたか。
    ///
    /// # 契約
    /// - 後: 覚えていれば真 @kani(companion_deeds)
    #[must_use]
    pub const fn done(self, deed: Deed) -> bool {
        self.0 & deed.bit() != 0
    }
}
