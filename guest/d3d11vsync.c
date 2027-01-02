/* Present が垂直の帰線を待つこと: 間隔 0 はすぐ戻り、間隔 1 と 4 は帰線の分だけ戻らない。写す出し方と順に入れ替える
 * 出し方、隠れた窓と表示中の窓で、10 回の呼び出しの合計の長さを大まかに比べる (更新の速さと画面の状態で細かい
 * 長さは変わる)。 */
#include "user.h"
#include "d3d11.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI QueryPerformanceCounter(long long *count);
IMPORT BOOL WINAPI QueryPerformanceFrequency(long long *count);
IMPORT DWORD WINAPI D3D11CreateDeviceAndSwapChain(void *adapter, DWORD type, HANDLE software, DWORD flags, const DWORD *levels, DWORD count, DWORD sdk, const DWORD *desc, void **chain, void **device, DWORD *level, void **context);

typedef DWORD(WINAPI *PRESENT)(void *chain, DWORD interval, DWORD flags);

static DWORD frequency;

static DWORD now(void) {
    long long count = 0;
    QueryPerformanceCounter(&count);
    /* 下の 32 ビットの差だけを使う。 */
    return (DWORD)count;
}

/* 10 回出して、成功した数と、合計のミリ秒を返す。 */
static DWORD took(void *chain, DWORD interval) {
    DWORD at, ok = 0, first = now();
    for (at = 0; at < 10; at++) {
        ok += SLOT(PRESENT, chain, 8)(chain, interval, 0) == 0;
    }
    put_value("ok", ok);
    return (now() - first) / (frequency / 1000u);
}

void entry(void) {
    static const DWORD LEVELS[] = {0xb000};
    static WNDCLASSA wc;
    static DWORD words[15];
    HWND window;
    void *chain = NULL, *made = NULL, *immediate = NULL;
    long long count = 0;
    DWORD effect, shown;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    QueryPerformanceFrequency(&count);
    frequency = (DWORD)count;
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "vsync";
    RegisterClassA(&wc);
    for (effect = 0; effect < 4; effect += 3) {
        for (shown = 0; shown < 2; shown++) {
            window = CreateWindowExA(0, "vsync", "vsync", 0x00CA0000u, 0, 0, 206, 109, NULL, NULL, GetModuleHandleA(NULL), NULL);
            ShowWindow(window, shown ? 5 : 0);
            /* 裏の面は窓の中の寸法。 */
            words[0] = 0;
            words[1] = 0;
            words[4] = 28;
            words[7] = 1;
            words[9] = 0x20;
            words[10] = 2;
            words[11] = (DWORD)window;
            words[12] = 1;
            words[13] = effect;
            put_value("effect", effect);
            put_value("shown", shown);
            put_value("make", D3D11CreateDeviceAndSwapChain(NULL, 5, NULL, 0, LEVELS, 1, 7, words, &chain, &made, NULL, &immediate));
            done();
            put_value("at-once", took(chain, 0) < 100);
            put_value("one", took(chain, 1) > 50);
            put_value("four", took(chain, 4) > 150);
            put_value("too-many", SLOT(PRESENT, chain, 8)(chain, 5, 0));
            done();
            DestroyWindow(window);
        }
    }
    ExitProcess(42);
}
