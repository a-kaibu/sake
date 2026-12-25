# DirectInput 7 まで (DINPUT.dll) の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。装置の形式・協調レベル・取得の規則は DirectInput 8 と同じで、[dinput8.md](dinput8.md) に置く。

## DirectInputCreateEx と CreateDeviceEx (guest/dinput7.golden、体験版 4025)

- DirectInputCreateEx の確かめる順は、NULL の出力先 (E_POINTER)、IID (E_NOINTERFACE)、NULL のモジュール、版。前の二つは出力先に何も書かず、最後のエラーも変えない。後の二つは NULL を書き、答えと最後のエラーは DirectInputCreateA と同じ。
- DirectInputCreateEx が受け取る IID は IDirectInput・IDirectInput2・IDirectInput7 の A と W だけで、照会では答える IUnknown も断る。
- CreateDeviceEx は IDirectInputDevice の三つの版の A と W のほかに IUnknown の IID も受け取る。断る IID は出力先に NULL を書き、知らない GUID より先に確かめる。答えは CreateDevice と同じで、成功と知らない GUID は最後のエラーを 0 にする。

## export する名前 (guest/exportsdi.golden、CI の Windows Server 2025、2026-12-22、体験版 9ecf)

- dinput.dll は DirectInputCreateA・DirectInputCreateEx・DirectInputCreateW と COM の四つ (DllCanUnloadNow・DllGetClassObject・DllRegisterServer・DllUnregisterServer) の
  七つ、dinput8.dll は DirectInput8Create・GetdfDIJoystick と COM の四つの六つを export する。GetProcAddress の答えはこの表で決める。

## マウス (guest/dinput5.golden)

- c_dfDIMouse の状態は 16 バイト: 動き X・Y と回転 Z の 4 バイトずつと、四つのボタン。動きと回転は読むたびに 0 へ戻り、間の動きは足し合わされる。取得より前の動きは入らない。動きは出来事の前のカーソルからの差で、ポインタの加速を受けた後の画素の数。
- SetCursorPos はカーソルだけを動かし、状態には出ない。
- 押しているボタンは 0x80。取得の前から押しているボタンも、取得してすぐ 0x80 に見える (held.state)。キーボードのキーは取得の後に届いた出来事だけが見える。
- SendInput の相対の動きは、既定の設定ではポインタの加速を受けて (5, 3) が (3, 2) になった。MOUSEEVENTF_ABSOLUTE の動きは加速を受けず、カーソルは座標 × 画面の長さ / 65536 を切り捨てた画素へ動く。
- dinput.dll のマウスは、出来事ごと・軸ごとに、6 画素を越える動きを半分 (0 へ切り捨て) にして足す (step.* の行)。ポインタの加速 (SPI_GETMOUSE の既定の 6・10・1) が倍にした動きを元に戻すもので、加速を受けない MOUSEEVENTF_ABSOLUTE の動きも半分になる。

## 作成と照会 (guest/dinput5.golden、体験版 0b71)

- DirectInputCreateA が作れる版は 0x0300・0x0500・0x050A・0x05B2・0x0602・0x061A・0x0700 だけ。版 0 は 0x80070015、0x0700 より新しい版は 0x8007047E、他は 0x80070481。成功と版の失敗は最後のエラーを 0x7A にし、NULL のモジュールは 0x80070057 で 0 にする。NULL の出力先 (E_POINTER) と集約 (0x80070057) は変えない。
- 三つの版の A の IID は一つのポインタで、W と IUnknown はそれぞれ別のポインタ。参照の数は一つ。
- 最後のエラーは、成功した Unacquire (S_FALSE でないもの) が 6 (ERROR_INVALID_HANDLE)、成功した Acquire は、dinput.dll の他の装置を取得していなくて DISCL_FOREGROUND なら 0、他は 6 (guest/dinput5.golden の alone・second・other の行)。dinput8.dll の Unacquire は変えない。
- CreateDevice は、成功も知らない GUID の失敗も最後のエラーを 0 にする (dinput8.dll の成功は 0x7A)。

## 軸を一つだけ読む形式・協調レベル・列挙 (guest/dinputwheel.golden、CI の Windows Server 2025、2026-12-22、体験版 9ecf)

- 吉里吉里2 はホイールだけを、GUID_ZAxis・DIDFT_AXIS | DIDFT_ANYINSTANCE のオブジェクトを一つ持つ 4 バイトの形式で読む。X・Y の軸でも同じで、
  8 バイトの後ろの半分に置けば前の 4 バイトは 0。値は前に読んでから (読んでいなければ取得してから) の動きの合計で、他の軸とボタンは書かれない。
- 据えられない形式は DIERR_INVALIDPARAM: データの大きさ 0・2、データの外の置き場 (大きさ 4 の 4 バイト目)、GUID_ZAxis のボタンと GUID_Key のボタン
  (マウスに無い必須のオブジェクト)。GUID_Key でも DIDFT_OPTIONAL があれば DI_OK。
- 状態の大きさは形式の dwDataSize だけを受け、他 (0・3・8) は DIERR_INVALIDPARAM で動きを消さない。
- SetCooperativeLevel は持ち主のあるウィンドウを受け、子ウィンドウは DISCL_FOREGROUND でも DISCL_BACKGROUND でも E_HANDLE。
  据えたウィンドウが前面でない間の Acquire は E_ACCESSDENIED。
- 新しいマウスの装置の CreateDevice は最後のエラーを 0 にする。
- EnumDevices(DIDEVTYPE_JOYSTICK, DIEDFL_ATTACHEDONLY) は、つながったものが無ければ呼び返しを呼ばずに DI_OK で最後のエラーは 0
  (dinput8.dll は ERROR_INSUFFICIENT_BUFFER)。NULL の呼び返しと知らない旗は DIERR_INVALIDPARAM。
