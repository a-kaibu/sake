# DirectSound の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## CoCreateInstance で作った装置 (guest/comdsound.golden、808 実機、体験版 7766)

- Initialize の前は、IUnknown の三つの方法だけが働き、CreateSoundBuffer・GetCaps・DuplicateSoundBuffer・SetCooperativeLevel・Compact・
  GetSpeakerConfig・SetSpeakerConfig は DSERR_UNINITIALIZED (0x887800AA) で、出力先にも最後のエラーにも触れない。
- Initialize(NULL) は DS_OK と最後のエラー 0、二度目は DSERR_ALREADYINITIALIZED で最後のエラーを変えない。後の答えは DirectSoundCreate の装置と同じ。
- 7 の装置も 0x24 の DSBUFFERDESC (guid3DAlgorithm が 0) を受ける。
- DuplicateSoundBuffer の NULL のバッファは E_INVALIDARG で、出力先に触れない。
- GetSpeakerConfig は毎回最後のエラーを 0x36B7 にする (DirectSoundCreate の装置でも、COM を初期化していなくても)。DirectSoundCreate の成功は最後のエラーを 0 にする。

## DirectSound (dsound.golden で確定)

- DirectSoundCreate の出力先 NULL は E_INVALIDARG、集約は CLASS_E_NOAGGREGATION。二度作ると別オブジェクト
- QueryInterface は本体の IID なら同じポインタ、IUnknown は本体とは別の facade。DirectSound8・Notify・バッファ IID などは E_NOINTERFACE
- 協調レベルは窓 NULL と 1-4 の外が E_INVALIDARG。1-4 は据え直せる。GetCaps は size 0x60・flags 0xf1f・100 から 200000
- CreateSoundBuffer: 一次は PRIMARY のみ・bytes 0・形式 NULL。二次は PCM 形式と 0 でない大きさが要る。制御フラグは通り、協調レベルを据えなくても作れる
- 二次バッファの Lock は終端を跨ぐと二つに分ける。offset が長さ以上・要求が長さを超える・長さ 0 は E_INVALIDARG。データはゲストのメモリに置き、ページ単位に揃えて確保する (揃えないと Misaligned)
- Lock は出力先を先に確かめる: 一つめの番地が NULL なら何も書かず、一つめの長さが NULL なら一つめの番地だけに 0 を書いて E_INVALIDARG。二つめは両方あるか両方 NULL (一つめの部分だけを書いて DS_OK)、片方だけなら E_INVALIDARG。範囲の誤りでも、NULL でない出力先には 0 を書く。止まったバッファの DSBLOCK_FROMWRITECURSOR・ENTIREBUFFER・4 は E_INVALIDARG (guest/dslock.golden、体験版 e155)
- 音量は 0 から -10000、パンは ±10000、周波数は 100 から 200000。周波数 0 は元の rate に戻す
- 再生位置は時計に錨を下ろして進める。Stop は位置を 0 に戻さない。status は再生 1・ループ 4
- DirectSoundEnumerateA は既定 (GUID NULL・cp932 の説明・module は空) と NVIDIA/Steam の endpoint を順に呼び返す。FALSE でも最後でも DS_OK。説明は cp932 の生バイト。装置の数・名前・GUID は機械と言語で変わる (CI のランナーは 2 個で英語) ので、ゲストは最初の一次の装置 (GUID NULL・説明は空でない・module は空) と数が 1 以上であることだけを書く
- DuplicateSoundBuffer は別ポインタに複写する。Compact は DS_OK、Initialize は作成済みで DSERR_ALREADYINITIALIZED、speaker config は 0x00140004 で SetSpeakerConfig は変えない
- バッファの Initialize は引数が揃えば DSERR_ALREADYINITIALIZED。SetFormat は一次だけ通り、二次は DSERR_INVALIDCALL。Restore は lost でなくても DS_OK

## DirectSound の通知 (dsound.golden)

- IDirectSoundNotify は DSBCAPS_CTRLPOSITIONNOTIFY 付きバッファだけから QueryInterface できる。Notify の自身は同じポインタ、IUnknown は別 facade。
- SetNotificationPositions は count 0/NULL を許し、非 0 count の NULL、末尾ちょうどか範囲外の位置、NULL/不正イベント、重複位置を E_INVALIDARG。DSBPN_OFFSETSTOP は有効。同じイベントを複数の位置に使える。再生中の設定・解除は DSERR_INVALIDCALL。
- 通知は DirectSound のサービススレッドが再生位置を時計で追い、位置を越えるとイベントを signal する。ループでは折り返しを数えて毎周 signal する。再生開始位置と同じ位置 (0 を含む) も再生開始で signal され、再生中に前へ位置を飛ばすと飛び越えた位置も signal される。明示の Stop で再生が止まるときだけ DSBPN_OFFSETSTOP を signal する。非ループ再生の自然な終わりでは signal されず、終わった後の Stop でも signal されない。サービスの入口は winmm と同じ音サービスの gate を使い、thread 番号で winmm/dsound を振り分ける。
- 通知イベントは DirectSound が保持しない。登録したハンドルを閉じると最後のハンドルならイベントは消え、通知の時刻を過ぎても合図されない。名前つきイベントを開き直しても新しいイベントになる (clv-*)。後ろへ位置を戻すと同じ通知は進み直したとき再度合図される (back-*)。通知の interface を全部手放しても登録は残り、通知は合図される (norel-*)。バッファを先に手放しても Notify は使え、最後の Notify を手放すとバッファも外れる (life-*・use-*)。二度目の QueryInterface は同じポインタで、参照を 0 まで手放して引き直しても実機では同じポインタだった。

## DirectSoundCreate の DSBUFFERDESC (guest/dsoundseven.golden、808、2026-12-21、体験版 2199)

- 序数 1 は DirectSoundCreate。
- 知らない guid3DAlgorithm は読み捨てる (3D の算法の GUID の節)。
- DS3DALG_NO_VIRTUALIZATION は DSBCAPS_CTRL3D が無ければ E_INVALIDARG (出力先は 0)。

## DirectSoundCreate の装置の 0x24 バイトの DSBUFFERDESC と一次バッファの旗 (guest/dsdesc7.golden、808 実機、2026-12-21、体験版 0b71)

- DSOUND.dll の序数 1 は DirectSoundCreate。IDirectSound の装置も 0x14 と 0x24 バイトの DSBUFFERDESC を受ける。0x20 と 0x28 は E_INVALIDARG で、出力先に触れない。
- 一次バッファの旗は DSBCAPS_PRIMARYBUFFER だけか、CTRLVOLUME か STICKYFOCUS を足して作れ、GetCaps は LOCSOFTWARE (8) を足した旗を返す。GLOBALFOCUS (0x8001) は E_INVALIDARG で、出力先に触れない (NULL も書かない)。
- 二次バッファ (0x80E0) の GetCaps は 0x80E8。複製も同じ。IDirectSoundBuffer8 の照会は E_NOINTERFACE。

## DirectSoundCreate8 (guest/dsound8.golden、808 実機、体験版 f5b8)

- 作成の行列は DirectSoundCreate と同じ: 出力先 NULL は E_INVALIDARG、集約は CLASS_E_NOAGGREGATION (出力先は 0)。
- 照会: IID_IDirectSound8 と IID_IDirectSound は同じポインタ、IID_IUnknown は別のポインタ、IID_IDirectSoundBuffer は E_NOINTERFACE。
- VerifyCertification は DS_UNCERTIFIED (1) を書いて DS_OK。
- DSBUFFERDESC は 0x14 と 0x24 のどちらも受ける。guid3DAlgorithm の扱いは 3D の算法の GUID の節。
- 一次バッファの作ったときの形式は 22050 Hz・2 チャンネル・8 ビット (avg 0xac44、align 2)。SetFormat の後は据えた形式。GetCaps は flags 9 (PRIMARY|LOCSOFTWARE)、大きさは形式に依らず 0x8000。
- 二次バッファ (0x14 でも 0x24 でも) は IID_IDirectSoundBuffer8 を同じポインタで返す。

## ウィンドウへ知らせるミキサー (winmm、guest/dxsound.golden、CI の Windows、体験版 4907)

- mixerOpen は CALLBACK_WINDOW のウィンドウを受け、線・制御・値を問うだけなら MM_MIXM_LINE_CHANGE・MM_MIXM_CONTROL_CHANGE は届かない。
  音量を変えると、値が同じでも線 1 から 6 の知らせが何周も届き、数と順は音の装置の側の都合で変わる (sake は知らせるミキサーの値の変更を止める)
- mixerGetControlDetailsA は MIXER_OBJECTF_HMIXER を付けても付けなくても同じ値を返す

## フレームの倍数でない長さの二次バッファ (guest/dsodd.golden、808 実機、2026-12-22、体験版 a3fd)

- CreateSoundBuffer は長さをフレーム (nBlockAlign) の倍数に切り上げて作る。44100 Hz・16 ビット・2 チャンネルの 207999 バイトは 208000 バイトになり、GetCaps・Lock・複製はその長さで答える。
- SetCurrentPosition はその長さより小さい位置を受け、GetCurrentPosition はその位置を含むフレームの頭を返す。長さ以上は E_INVALIDARG。
- 一度だけ鳴らして終わったバッファの状態は 0、位置は 0。DirectSoundCreate と DirectSoundCreate8 の装置で同じ。

## 一次バッファと協調レベル (guest/dsprimary.golden、808、2026-12-21、体験版 a3fd)

- SetFormat は、協調レベルを据えていないか 1 なら DSERR_PRIOLEVELNEEDED (0x88780046)、2 と 3 なら DS_OK。
- Lock は 0 から 3 のどのレベルでも、大きさが範囲の外でも 0 でも DSERR_PRIOLEVELNEEDED で、四つの出力は 0。
- Play はループしないと E_INVALIDARG、ループすれば DS_OK で GetStatus は 5。Restore と Stop は DS_OK。

## 作った後に読み込まれている DLL (guest/soundmods.golden、808、2026-12-22、体験版 a3fd)

- DirectSoundCreate と DirectSoundCreate8 は、dsound と一緒に読み込まれる DLL の他に audioses・clbcatq・devobj・mmdevapi・resourcepolicyclient
  などを載せ、Release の後も残る。dxgi は載せない。

## 序数 (guest/dsoundord.golden、808、2026-12-21、体験版 113f)

- 序数 1 は DirectSoundCreate、2 は DirectSoundEnumerateA、11 は DirectSoundCreate8。

## 据えられる音の形式 (guest/dsformat.golden、CI の Windows、2026-12-22、体験版 9ecf)

- 値の合わない PCM・浮動小数・WAVEFORMATEXTENSIBLE (フレーム、平均、8 の倍数でないビット、50 Hz と 300000 Hz、cbSize が 22 より小さい、有効なビットが器より多い) は、協調レベルを見る前に E_INVALIDARG。CreateSoundBuffer は出力先に触れない。
- 一次バッファは ADPCM・MP3・番号 0 も DS_OK で覚える。3 チャンネル以上の PCM は WAVEFORMATEXTENSIBLE でなければ DSERR_ALLOCATED。16 ビットの器の 8 ビットの PCM は、8 ビットの PCM に直して覚える。
- 二次バッファは、知らない形式に NULL を書いて E_NOTIMPL、3 チャンネル以上の PCM と 16 ビットの器の 8 ビットの PCM に NULL を書いて E_INVALIDARG。24・32 ビット、浮動小数、6 チャンネルの WAVEFORMATEXTENSIBLE は作れる。
- GetFormat は PCM なら 18 バイト (cbSize は 0)、他は 18 + cbSize バイト。入れ物が足りなければ何も書かずに E_INVALIDARG。書く先が NULL なら数だけを答える。有効なビットの 0 は器のビットの数になる。

## 装置の GUID (guest/dsguid.golden、808 実機、2026-12-22、体験版 4025)

- DirectSoundCreate・DirectSoundCreate8・IDirectSound::Initialize は同じ GUID を受ける: NULL、16 バイトとも 0、DSDEVID_DefaultPlayback、
  DSDEVID_DefaultVoicePlayback、列挙した装置の GUID。どれも GetCaps の旗は 0xF1F。体験版 4025 は 0 の GUID で作る。
- 録音の既定の GUID (DSDEVID_DefaultCapture・DSDEVID_DefaultVoiceCapture) と知らない GUID は DSERR_NODRIVER (0x88780078)、最後のエラー 0 で、
  出力先に触れない。
- 出力先 NULL (E_INVALIDARG)、集約 (CLASS_E_NOAGGREGATION)、GUID の順に確かめ、前の二つは最後のエラーを変えない。
- 使える装置の Initialize は GUID を見ずに DSERR_ALREADYINITIALIZED。DSERR_NODRIVER になった装置は、正しい GUID でやり直せる。

## 装置の GUID・一次バッファの旗 (guest/dsdesc.golden、体験版 4907)

- 序数 1 は DirectSoundCreate、序数 2 は DirectSoundEnumerateA。
- DirectSoundEnumerateA の渡した GUID はどれも DirectSoundCreate で作れる (IDirectSound8 の照会は E_NOINTERFACE のまま)。無い GUID は DSERR_NODRIVER (0x88780078) で出力先に触れない。
- DirectSoundCreate の装置も 0x24 バイトの DSBUFFERDESC を受ける。協調レベルを据える前でも、一次 (旗 5) と二次 (旗 0) を作れる。
- 一次バッファは STATIC (0x2)・CTRLFREQUENCY (0x20)・CTRLPOSITIONNOTIFY (0x100)・CTRLFX (0x200)・GLOBALFOCUS (0x8000) のどれかがあると E_INVALIDARG。LOCHARDWARE・LOCSOFTWARE・CTRL3D・CTRLPAN・CTRLVOLUME・STICKYFOCUS・GETCURRENTPOSITION2 は受け、GetCaps の旗は渡した旗と LOCSOFTWARE の論理和。LOCDEFER (0x40000) は 0x24 バイトなら受け、0x14 バイトでは E_INVALIDARG。

## 複製と制御の旗 (guest/dsdup8.golden、体験版 e155)

- DirectSoundCreate8 と DirectSoundCreate の装置の DuplicateSoundBuffer は同じ答え。複製は元の GetCaps の旗・音量・パン・周波数を写し、位置は 0。
  中身は元と共有し、元を手放した後も残る。後から変えた音量と位置は互いに独立。成功しても最後のエラーは ERROR_SXS_KEY_NOT_FOUND
- 8 の装置の複製は IDirectSoundBuffer8 の照会に自身を返し、7 の装置の複製は E_NOINTERFACE
- 音量・パン・周波数の制御の旗 (0x80・0x40・0x20) の無いバッファは、読むのも変えるのも DSERR_CONTROLUNAVAIL で、出力先に触れない。
  範囲の外の値と NULL の出力先の E_INVALIDARG が先
- SetSpeakerConfig は構成 0〜9 (ステレオの 4 は開き 5〜180 度つきも) で DS_OK を返し、値は変えない。他は E_INVALIDARG。CreateSoundBuffer が記述の形式とバイト数の組で断るときは、出力先に触れない (guest/dsoundwidth.golden、32 ビットと x64)。

## 3D の算法の GUID (guest/dsoundalg.golden、CI の Windows、2027-01-01)

DirectSoundCreate と DirectSoundCreate8 の装置は同じ答え。

- 0 と知らない GUID は、一次・二次のどの旗でも DS_OK (読み捨てる)。
- DS3DALG_NO_VIRTUALIZATION・HRTF_FULL・HRTF_LIGHT は、DSBCAPS_CTRL3D のある二次バッファだけが受ける。一次バッファ
  (CTRL3D があっても) と CTRL3D の無いバッファは E_INVALIDARG で、出力先は 0。
- HRTF は使えず仮想化なしになる。LOCDEFER の無いバッファは CreateSoundBuffer が DS_NO_VIRTUALIZATION (0x0878000A) で
  バッファを作り、Play は DS_OK。LOCDEFER のバッファは作成が DS_OK で、最初の Play と Stop の後の Play が
  DS_NO_VIRTUALIZATION (複製も同じ)。鳴っている間と、鳴り終わって Stop していない間の Play は DS_OK。
- LOCDEFER の二次バッファの GetCaps は LOCSOFTWARE を足さず、再生しても変わらない。一次バッファは足す。

## 旗・記述の大きさ・GetCaps の大きさ・照会 (guest/dsoundrest.golden、CI の Windows、2027-01-02)

- DSBUFFERDESC の大きさは 0x14 と 0x24 だけを受け、他は E_INVALIDARG (7 と 8 の装置)。
- 定義の無い旗、LOCHARDWARE と LOCSOFTWARE の両方、LOCDEFER と置き場所の旗の組は E_INVALIDARG。TRUEPLAYPOSITION は受ける。
- 8 の装置の二次バッファは CTRL3D と CTRLPAN の組を E_INVALIDARG にする。7 の装置は受ける。
- 7 の装置は CTRLFX と旗 0x2000 を DSERR_DS8_REQUIRED にする。8 の装置は、CTRLFX のバッファが 150 ミリ秒分
  (サンプル数は切り捨て) より短ければ DSERR_BUFFERTOOSMALL、LOCHARDWARE と組むと E_NOTIMPL (出力先に NULL)。
  他の断りは出力先に触れない。
- 装置の GetCaps は大きさ 0x60 だけ、バッファの GetCaps は 0x14 だけを受け、他は E_INVALIDARG。
- IUnknown の facade への照会は、本体の照会と同じ答えで本体のポインタを返す。IDirectSound8 と IDirectSoundBuffer8 は
  8 の装置だけで、一次バッファは IDirectSoundBuffer8 に E_NOINTERFACE。
- 装置を手放した後の一次バッファは SetFormat・GetFormat・Lock・GetStatus が E_INVALIDARG で出力先に触れない回もあれば、
  プロセスが落ちる回もある (解放済みのメモリを使っている) ので、ゲストには残していない。
