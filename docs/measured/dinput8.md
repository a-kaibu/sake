# DirectInput 8 の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## キーボードの取得と状態 (guest/dinputfg.golden、guest/dinputscan.golden)

- 状態には、Acquire の後に届いたキーの出来事だけが出る。取得の前から押しているキーは、離して押し直すまで出ない。
- DISCL_FOREGROUND の Acquire は、ウィンドウが前面でなければ 0x80070005 で、その後の GetDeviceState は 0x8007000C。
- 前面を失うのは、ウィンドウのスレッドがメッセージを取り出して WM_ACTIVATE (WA_INACTIVE) が届いたとき。別のスレッドのウィンドウが前面になっても、それまでは状態を読める。失うと GetDeviceState は 0x8007001E を返し続け、次の Acquire か Unacquire (S_FALSE) まで変わらない。前面が戻っても、取得し直すまで状態は読めない。DISCL_BACKGROUND と協調レベルを据えていない装置は、前面を失っても取得したまま。
- 最後のエラーを 0 にするのは、DISCL_FOREGROUND の成功した Acquire と、プロセスで初めて成功した Acquire だけ。
- キーの番号は走査コードの下の 7 ビットに拡張キーの 0x80 を足したもの。右の Shift は拡張キーの印や 0x80 があっても 0x36、拡張キーの印のある 0x2A (偽の Shift) はどの番号も変えない。仮想キーの番号は関わらない。日本語の 106 キーボードの PC では拡張でない 0x76 (F24) が 0 になった。sake のキーボードは GetKeyboardType の答えのとおり 101・102 キー。

## 作成と照会 (guest/dinput8.golden、体験版 e155)

- DirectInput8Create の確かめる順は、出力先 NULL (E_POINTER)、IID (E_NOINTERFACE。最後のエラーは変えない)、NULL のモジュール (E_INVALIDARG、最後のエラー 0。版が誤っていても同じ)、版。版 0 は 0x80070015、0x0800 より古い版は 0x80070481、新しい版は 0x8007047E。成功と版の失敗は最後のエラーを 0x7A (ERROR_INSUFFICIENT_BUFFER) にする。
- A・W・IUnknown は互いに別のポインタで、同じ IID の照会はいつも同じポインタ。参照の数はどのポインタからも同じ一つ。IDirectInput8 を放しても、作った装置は残って動く。
- CreateDevice は呼ぶたびに別の装置を作る。知らない GUID は 0x80040154 で最後のエラーは 0。EnumDevices は、つながったゲームコントローラーが無ければ呼び返さずに DI_OK で最後のエラーは 0x7A (入力の装置の多い PC では 0 になった。sake の機械は装置の無い CI の Windows の形)。

## 形式と協調レベル (guest/dinput8.golden)

- SetDataFormat は構造体の大きさ 24 とデータの大きさ (4 の倍数) を確かめる。NULL は E_POINTER。取得している間は、正しい引数なら 0x800700AA。
- SetCooperativeLevel は DISCL_EXCLUSIVE・NONEXCLUSIVE のちょうど一つと FOREGROUND・BACKGROUND のちょうど一つを求める。EXCLUSIVE | BACKGROUND は E_NOTIMPL、FOREGROUND の NULL のウィンドウは E_HANDLE、BACKGROUND の NULL は通る。取得している間は、旗やウィンドウが誤っていても 0x800700AA。
- 形式を据えない Acquire は E_INVALIDARG。協調レベルを据えなくても、形式があれば取得できる。

## プロパティ (guest/dinputproperty.golden)

- 確かめる順は、dwHeaderSize が 16 か、DIPH_DEVICE の dwObj が 0 か (違えば E_INVALIDARG)、指すオブジェクトがあるか (無ければ 0x80070002)、大きさがプロパティと合うか (違えば E_INVALIDARG)、番号ごとの規則。
- 装置の読み出しは、緩衝の大きさ・軸の形式・力の強さ (初めは 10000)・利用者の名前 (空の文字列で S_FALSE) だけが答える。オブジェクトは、軸の刻み (X と Y は 1、ホイールは 120)、軸の範囲 (32 ビットの全て)、キーの名前と走査符号、応用の値を答える。他は E_NOTIMPL (11 番と 21 番は E_INVALIDARG)。
- 読むだけのプロパティを据えると 0x80070005。装置の死角・飽和は S_OK で何も起こらない。
- DIPROP_APPDATA はオブジェクトごとに据える。取得している間は 0x800700AA。GetDeviceData の uAppData に出て、据えていないオブジェクトは -1。SetDataFormat で全て忘れる。

## dinput.dll の装置 (guest/dinput5data.golden)

版 0x500 と 0x700 は同じ。dinput8.dll と違うのは次の点だけ。

- GetDeviceData は dwObjectData が 16 のときだけ読む。他の大きさは、緩衝の有無も取得も見ずに DI_OK で、数も中身も変えず、出来事も残る。
- dinput8 で足されたプロパティ (キーの名前・走査符号・応用の値・利用者の名前) は E_NOTIMPL。

## 装置の一覧の外の方法 (guest/dinputmethods.golden)

A と W、dinput.dll (版 0x700) と dinput8.dll、キーボードとマウスで同じ。違いは次の二つ。

- Initialize が受ける版は作るときと同じ (DLL の世代ごと)。装置の Initialize は別のシステムの装置の GUID を渡しても装置を変えない。
- SendDeviceData が扱う記録の大きさは、dinput8.dll が 20、dinput.dll が 16。他の大きさは取得を見ずに DI_OK。

## 排他の前面の取得 (guest/dinputexcl.golden)

DISCL_EXCLUSIVE | DISCL_FOREGROUND。

- 取得している装置の入力は、ウィンドウの普通のメッセージにならない (マウスは WM_NCHITTEST と WM_SETCURSOR も来ない)。GetAsyncKeyState は変わる。キーボードでは GetKeyState は変わらず、Alt+F4 でウィンドウは閉じない。
- マウスの取得は、ウィンドウのスレッドの表示の数を 2 減らし、カーソルをウィンドウ (クライアントでなく) の中央へ置く。やめると数を戻し、カーソルをその取得の前の位置へ戻す (二つ取得していれば、取得ごとの前の位置)。排他のマウスが無くなると WM_MOUSEMOVE が届く。SetCursorPos は取得中も動かせる。
- 前面を失うと取得を失い、数と位置はすぐ戻る。装置の Release でも戻る。
- 前面に結び付いた他の装置を取得している間の、二度目より後の FOREGROUND の Acquire は、最後のエラーを変えない。
- 取得は、プロセスのその装置の生の入力の登録を置き換え、やめると登録は無くなる。取得している間にアプリが RegisterRawInputDevices で登録すると、入力は普通のメッセージと WM_INPUT になり、装置の状態は 0。登録を取り消しても、取り直すまで状態は 0 のまま。
