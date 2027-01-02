/* Present の待ち方を測るための一時的なゲスト。 */
#include "user.h"
#include "d3d11.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT void WINAPI Sleep(DWORD milliseconds);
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

static void run(void *chain, DWORD interval, DWORD pause) {
    DWORD at, last;
    put_value("interval", interval);
    put_value("pause", pause);
    last = now();
    for (at = 0; at < 10; at++) {
        DWORD answer, next;
        if (pause) {
            Sleep(pause);
            last = now();
        }
        answer = SLOT(PRESENT, chain, 8)(chain, interval, 0);
        next = now();
        put_value("hr", answer);
        put_value("us", (next - last) / (frequency / 1000000u));
        last = next;
    }
    done();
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
    put_value("frequency", frequency);
    done();
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "vsync";
    RegisterClassA(&wc);
    for (effect = 0; effect < 4; effect += 3) {
        for (shown = 0; shown < 2; shown++) {
            window = CreateWindowExA(0, "vsync", "vsync", 0x00CA0000u, 0, 0, 206, 109, NULL, NULL, GetModuleHandleA(NULL), NULL);
            ShowWindow(window, shown ? 5 : 0);
            words[0] = 64;
            words[1] = 64;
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
            run(chain, 0, 0);
            run(chain, 1, 0);
            run(chain, 2, 0);
            run(chain, 4, 0);
            run(chain, 1, 40);
            SLOT(PRESENT, immediate, 2)(immediate, 0, 0);
            SLOT(PRESENT, chain, 2)(chain, 0, 0);
            SLOT(PRESENT, made, 2)(made, 0, 0);
            DestroyWindow(window);
        }
    }
    ExitProcess(42);
}
