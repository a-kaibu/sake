# DXGI の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、808 実機、体験版 35b2) から決めた規則。規則を変えるときは golden を測り直す。
CI のランナーとの違いは `guest/windows-2025/<名前>.diff` に置く。

## 工場・アダプタ・出力 (dxgifirst・d3d11output)

- CreateDXGIFactory と CreateDXGIFactory1 は答える面があれば参照 1、無ければ工場を作らず E_NOINTERFACE で NULL を書く。
- EnumAdapters は尋ねるごとに新しい、工場の参照を一つ持つオブジェクトを返す。終わりは NULL を書いて DXGI_ERROR_NOT_FOUND、出力先 NULL は DXGI_ERROR_INVALID_CALL。
- sake のアダプタは Windows の Microsoft Basic Render Driver の値。0 番だけが画面の出力を持ち、1 番はソフトウェアの旗 (2) を持つ。専用のメモリは 0。
- IUnknown は DXGI のオブジェクトでは主な面、Direct3D 11 のオブジェクトでは別の面。
- SetPrivateData は物ごとに一つで、どの面から尋ねても同じ。足りない置き場は DXGI_ERROR_MORE_DATA で要る大きさを書く。
- 最初の GetContainingOutput の後の最後のエラーは機械で違う (808 は触らず、CI のランナーは 0)。

## 画面の設定の一覧 (dxgimodes)

- 画面へ出せる形なら、一覧は EnumDisplaySettingsA の 32 ビットの設定と同じ大きさが同じ順に並ぶ。刷新は 64/1、走査は順次、拡大の仕方は決めない。
- 旗が DXGI_ENUM_MODES_STEREO だけなら DXGI_ERROR_INVALID_CALL で何も書かない。出せない形は 0 個で S_OK。置き場が足りなければ入るだけ書いて DXGI_ERROR_MORE_DATA。

## 画面の鎖 (d3d11swap・d3d11output)

- CreateSwapChainForHwnd は装置・窓・説明のどれかが NULL なら出力先に触れず DXGI_ERROR_INVALID_CALL。画面へ出せない形・深さの形・標本 0は E_INVALIDARG、数 0・17 と合わない出し方は DXGI_ERROR_INVALID_CALL で、NULL を書く。
  作りかけて拒む誤りだけが最後のエラーを 2 にする。よければ最後のエラーを変えない。同じ窓に二つ目も作れる。
- GetFullscreenDesc は渡した説明を返し、渡さなければ刷新の速さは 0/1。GetWindowAssociation は MakeWindowAssociation の後も NULL。旗 8 は DXGI_ERROR_INVALID_CALL。
- GetBuffer は 0 番だけ。裏の面の最初の中身は決まっていない (808 で走らせるたびに変わる) ので、ゲストは塗ってから読む。
- Present は隠れた窓でも S_OK で出した数を増やし、最後のエラーは 0。DXGI_PRESENT_TEST は何もしない。待つ数 5 は DXGI_ERROR_INVALID_CALL。中身と結び付けは残る。
- ResizeTarget は SetWindowPos(窓, NULL, 位置, 中の寸法に合わせた窓の寸法, SWP_NOMOVE|SWP_NOZORDER) と同じ列: 0x46・0x24・0x83・0x85・0x14・0x47・5。
  縮めるだけなら WM_PAINT は来ない。同じ大きさなら 0x46 と 0x24 だけで最後のエラーを変えず、他は 0 にする。説明 NULL は DXGI_ERROR_INVALID_CALL。
- ResizeBuffers はゲストが裏の面か、その見え方を持つ間は DXGI_ERROR_INVALID_CALL。文脈に結び付いているだけなら通り、結び付きは外れる。0 の数・形は前のまま、0 の寸法は窓の中の寸法 (高さ 0 は 8)。画面へ出せない形は E_INVALIDARG。
- SetFullscreenState(FALSE, NULL) は最後のエラーを変えず S_OK、GetFullscreenState は 0 と NULL。出力の無いアダプタの装置の鎖では GetContainingOutput と GetFrameStatistics が DXGI_ERROR_UNSUPPORTED。
- カーソルが窓の上にあると WM_SETCURSOR と WM_NCMOUSEMOVE が割り込む。ゲストはマウスのメッセージを数えない。

## 工場・アダプタ・装置の残り (dxgimore・dxgiwork・dxginotify、CI の Windows)

- 工場の GetParent はどの IID でも E_NOINTERFACE で NULL。IsCurrent は TRUE。モジュールが NULL の CreateSoftwareAdapter は DXGI_ERROR_INVALID_CALL で NULL。GetSharedResourceAdapterLuid は共有でないハンドルに 0x88760873、ハンドルか出力先が NULL なら DXGI_ERROR_INVALID_CALL で、出力先に触れない。
- 画面の状態の知らせは登録した時に一度届く (イベントは立ち、窓には渡したメッセージが wParam・lParam とも 0 で積まれる)。番号は工場と知らせの種類ごとに 1 からの空いた一番小さい数。同じ窓か同じイベントの二度目、NULL は DXGI_ERROR_INVALID_CALL。無い窓は最後のエラー 1400、開いていないハンドルは 6。無い番号の取り消しは何もしない。
- CheckInterfaceSupport は ID3D10Device と ID3D10Device1 にだけ描画器の版を書いて最後のエラーを 0 にする (出力先 NULL でも S_OK)。他は出力先に触れず DXGI_ERROR_UNSUPPORTED。GetDesc2 の切り替えの細かさは画面のアダプタが 0、ソフトウェアのアダプタが 4。
- CreateSurface の結び先は使い道の SHADER_INPUT・RENDER_TARGET_OUTPUT・UNORDERED_ACCESS の和で、BACK_BUFFER と DISCARD_ON_PRESENT は E_INVALIDARG。数 0 は何もせず S_OK。作らないときは出力先に触れない。ハンドルが 0 の共有の指定は DXGI_ERROR_INVALID_CALL で最後のエラー 126。
- QueryResourceResidency はいつも 2 (共有のメモリ)。
- OfferResources は順 1 から 3。手放したままの資源が一つでもあれば E_INVALIDARG で何も手放さない (一度の呼び出しの中の重複はよい)。ReclaimResources も全てが手放されているときだけ行い、捨てたかは FALSE。出力先は NULL でもよい。
- EnqueueSetEvent は NULL と開いていないハンドルに E_INVALIDARG。イベントはすぐに立つ。

## 古い形の説明の鎖 (guest/dxgilegacy.golden)

- `IDXGIFactory::CreateSwapChain` と `CreateSwapChainForHwnd` の鎖の工場は、装置のアダプタの工場。尋ねた工場ではない。鎖は装置の参照を一つ、その工場の参照を二つ持つ。
- 古い形の説明の鎖の `GetDesc1` は、透けの扱いが DXGI_ALPHA_MODE_IGNORE。`GetFullscreenDesc` は説明の刷新の速さ・走査・伸ばし方・窓の中の写し。
- 裏の面の結び先は、使い道の SHADER_INPUT・RENDER_TARGET_OUTPUT・UNORDERED_ACCESS の和で、SHARED は足さない。
- 幅が 0 の鎖は、幅と高さの両方がウィンドウの中の寸法になる。
- 出し方 0・1・3・4 と、標本 1・4 の裏の面を受ける。順に入れ替える出し方は裏の面が 2 以上。プロセスで最初の順に入れ替える出し方の鎖を作ると、最後のエラーが 0 になる。
- `D3D11CreateDevice` と `D3D11CreateDeviceAndSwapChain` は、装置も文脈も鎖も頼まなければ S_FALSE で、最後のエラーは ERROR_MOD_NOT_FOUND (段は書く)。文脈を頼まなければ、装置の参照は一つ。
- 鎖の説明が拒まれた `D3D11CreateDeviceAndSwapChain` は、渡した出力先の全てに 0 を書く。

## Present が垂直の帰線を待つ長さ (60 Hz の実機、Microsoft Basic Render Driver と実機の描画器、guest/d3d11vsync.golden)

- 順に入れ替える出し方 (FLIP_DISCARD) は、装置の MaximumFrameLatency (既定 3) の枚数まで待たずに積み、以後は一回ごとに 間隔 × 周期。間隔を 0 に替えても、積んだ分を待つ。Set(0) の後の Get は 0。
- 写す出し方 (DISCARD) は MaximumFrameLatency に関わらない。間隔 1 は表示中の窓で前の画面が見えるまで (間に 40 ms 眠ればすぐ戻る)、隠れた窓では出した画面が見えるまで。間隔 0 は待たない。
- 写す出し方の間隔 2 と 4 は一回ごとの長さが揃わない (0.3 ms と 46 ms、31 ms と 46 ms が交互)。sake は間隔のとおりに 間隔 × 周期 で並べる。
- CI の Windows の仮想の画面では長さが一定しないので、ゲストは 10 回の合計を大まかに比べる。

## 寸法の違う窓への Present (guest/d3d11stretch.golden、CI の Windows)

- 写す出し方 (DISCARD・SEQUENTIAL) は、窓の画素の中心が当たる裏の面の一番近い画素 (ちょうど境目は後の画素)。
- 順に入れ替える出し方 (FLIP_SEQUENTIAL・FLIP_DISCARD、伸ばし方 STRETCH) は線形の補間。読む座標は 1/256 に丸め、縁は一番外の画素。先に縦の二組を混ぜて 8 ビットに丸め、次に横に混ぜて丸める。

## IDXGIFactory3 から 6、IDXGIAdapter3・4、裂けを許す鎖 (guest/dxgilater.golden、CI の Windows)

- 工場は IDXGIFactory3 から 6 の照会に同じ面で答える (CreateDXGIFactory の工場も)。アダプタは IDXGIAdapter3・4 に同じ面で答える。
- GetCreationFlags は 0。CheckFeatureSupport の DXGI_FEATURE_PRESENT_ALLOW_TEARING は 4 バイトで TRUE。他の番号と長さは DXGI_ERROR_INVALID_CALL で何も書かない。
- EnumAdapterByLuid・EnumWarpAdapter・EnumAdapterByGpuPreference は毎回新しいアダプタを渡す。好みの値で順は変わらない。無い LUID と番号は DXGI_ERROR_NOT_FOUND、出力先が NULL なら DXGI_ERROR_INVALID_CALL、アダプタの答えない IID は E_NOINTERFACE。
- QueryVideoMemoryInfo は節 0 だけを受け、LOCAL は使ってよい量と予約できる量が 0 でなく、NON_LOCAL はすべて 0。使っている量は 256 MiB のテクスチャを作っても 0。量は機械で変わる。SetVideoMemoryReservation は 0 を含むどの量も E_INVALIDARG。
- 知らせの登録の番号は種類ごとに 1 から。保護の知らせはイベントを立てず、メモリの量の知らせは登録した時に立つ。同じイベントの二度目、NULL のイベントか番号の置き場は DXGI_ERROR_INVALID_CALL。開いていないハンドルは最後のエラー 6 で、保護は E_OUTOFMEMORY、メモリの量は DXGI_ERROR_INVALID_CALL。
- GetDesc3 は GetDesc2 の欄で、旗に 0x2C が足される。
- DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING (0x800) は順に入れ替える出し方の鎖だけ (他は DXGI_ERROR_INVALID_CALL)。ResizeBuffers はこの旗の有無を変えられない (E_INVALIDARG)。DXGI_PRESENT_ALLOW_TEARING (0x200) はその旗の鎖で間隔 0、DXGI_PRESENT_TEST が無い時だけで、他は DXGI_ERROR_INVALID_CALL。
