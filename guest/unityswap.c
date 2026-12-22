/*
 * Unity 5.6 のプレイヤーが、見えて前面のウィンドウの画面へ出す鎖を毎枚合わせ直す順 (体験版 35b2 の VBB.exe) の縦断シナリオ。
 *
 * - chain.*: 見えるウィンドウの CreateSwapChainForHwnd。
 * - target.*: 10 画素だけ違う大きさ (fit)・今と同じ大きさ・小さい・大きい ResizeTarget の間にウィンドウへ届くメッセージ。
 * - full.*: SetFullscreenState(0)。
 * - buffers.*: ResizeBuffers。
 * - present.*: 中と同じ大きさの Present。
 */
#include "unity.h"
/* dxgi.h の同じ名前の書き方 (前に空白を置く) は使わない。 */
#define put_value put_spaced_value
#include "d3d11.h"
#undef put_value

/* DXGI_SWAP_CHAIN_DESC1。 */
typedef struct {
    DWORD width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags;
} CHAIN;

typedef DWORD(WINAPI *CREATE_CHAIN)(void *factory, void *device, HWND hwnd, const CHAIN *desc, const DWORD *full, void *output, void **chain);
typedef DWORD(WINAPI *TWO_WORDS)(void *object, DWORD first, DWORD second);
typedef DWORD(WINAPI *SET_FULL)(void *chain, DWORD full, void *output);
typedef DWORD(WINAPI *RESIZE)(void *chain, DWORD buffers, DWORD width, DWORD height, DWORD format, DWORD flags);
typedef DWORD(WINAPI *RETARGET)(void *chain, const DWORD *mode);

static void frame(const char *names[4], HWND window, void *made, DWORD width, DWORD height) {
    DWORD mode[7] = {width, height, 0, 1, 0x1C, 0, 0};
    call_begin(names[0]);
    call_end(names[0], SLOT(RETARGET, made, SWAP_CHAIN3_RESIZE_TARGET)(made, mode));
    state(names[0], window);
    call_begin(names[1]);
    call_end(names[1], SLOT(SET_FULL, made, SWAP_CHAIN3_SET_FULLSCREEN_STATE)(made, 0, NULL));
    call_begin(names[2]);
    call_end(names[2], SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, width, height, 0x1C, 0));
    call_begin(names[3]);
    call_end(names[3], SLOT(TWO_WORDS, made, SWAP_CHAIN3_PRESENT)(made, 0, 0));
}

void entry(void) {
    static const char *FIT[] = {"target.fit", "full.fit", "buffers.fit", "present.fit"};
    static const char *SAME[] = {"target.same", "full.same", "buffers.same", "present.same"};
    static const char *SMALL[] = {"target.small", "full.small", "buffers.small", "present.small"};
    static const char *LARGE[] = {"target.large", "full.large", "buffers.large", "present.large"};
    static const DWORD FULL[5] = {0, 1, 0, 0, 1};
    CHAIN desc = {400, 300, 0x1C, 0, 1, 0, 0x30, 1, 0, 0, 0, 0};
    void *dxgi = NULL, *adapter = NULL, *factory = NULL, *made = NULL;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("unityswap: start\r\n");
    window = open_window();
    /* 作った直後の置き場は画面で変わる。 */
    place("move", window, NULL, 0, 0, 0, 0, SWP_SLIDE);
    place("show", window, HWND_TOPLESS, 0, 8, 406, 329, SWP_REVEAL);
    take_front(window);
    open_device();
    SLOT(QUERY, device, QUERY_INTERFACE)(device, &IID_DXGI_DEVICE, &dxgi);
    SLOT(GET, dxgi, DXGI_DEVICE3_GET_ADAPTER)(dxgi, &adapter);
    SLOT(QUERY, adapter, FACTORY2_GET_PARENT)(adapter, &IID_DXGI_FACTORY2, &factory);
    call_begin("chain");
    call_end("chain", SLOT(CREATE_CHAIN, factory, FACTORY2_CREATE_SWAP_CHAIN_FOR_HWND)(factory, device, window, &desc, FULL, NULL, &made));
    drain();
    frame(FIT, window, made, 400, 300);
    drain();
    frame(SAME, window, made, 400, 300);
    drain();
    frame(SMALL, window, made, 320, 240);
    drain();
    frame(LARGE, window, made, 640, 480);
    drain();
    put("unityswap: end\r\n");
    ExitProcess(42);
}
