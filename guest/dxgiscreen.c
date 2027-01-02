/*
 * 画面の出力のあるアダプタの鎖の全画面の切り替え。最初のアダプタで装置と鎖を作り、全画面にして戻す間の答えと、ウィンドウの形と
 * メッセージを書く。
 *
 * 画面の大きさは機械で変わるので、CI の Windows (windows-2025) だけで測る。
 */
#include "user.h"
#include "input.h"
#include "d3d11.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);

typedef struct {
    DWORD width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags;
} CHAIN;

/* DXGI_SWAP_CHAIN_DESC。 */
typedef struct {
    DWORD width, height, numerator, denominator, format, order, scaling, samples, quality, usage, buffers;
    HWND window;
    DWORD windowed, effect, flags;
} LEGACY;

typedef DWORD(WINAPI *CREATE_FOR_HWND)(void *factory, void *device, HWND hwnd, const CHAIN *desc, const void *full, void *output, void **chain);
IMPORT DWORD WINAPI D3D11CreateDeviceAndSwapChain(void *adapter, DWORD type, HANDLE software, DWORD flags, const DWORD *levels, DWORD count, DWORD sdk, const LEGACY *desc, void **chain, void **device, DWORD *level, void **context);
typedef DWORD(WINAPI *CREATE_LEGACY)(void *factory, void *device, LEGACY *desc, void **chain);
typedef DWORD(WINAPI *SET_FULL)(void *chain, DWORD full, void *output);
typedef DWORD(WINAPI *GET_FULL)(void *chain, DWORD *full, void **output);
typedef DWORD(WINAPI *RESIZE)(void *chain, DWORD buffers, DWORD width, DWORD height, DWORD format, DWORD flags);
typedef DWORD(WINAPI *PRESENT)(void *chain, DWORD interval, DWORD flags);

static void *factory;
static HWND window;
static DWORD listening;
/* 全画面から戻す間の WM_ERASEBKGND は、WM_WINDOWPOSCHANGED の前に届くことも後に届くこともある (同じ Windows で実行ごとに変わる)。 */
static DWORD leaving;

static BOOL of_mouse(UINT msg) {
    return msg == 0x0020u || msg == 0x0084u || (msg >= 0x00A0u && msg <= 0x00A9u) || (msg >= 0x0200u && msg <= 0x020Eu) || (msg >= 0x02A0u && msg <= 0x02A3u);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (listening && msg < 0xC000u && msg != 0x003Du && msg != 0x007Fu && msg != 0x0088u && msg != 0x0282u && msg != 0x000Du && msg != 0x000Eu && msg != 0x0164u && !of_mouse(msg) && !(leaving && msg == 0x14u)) {
        put("  message");
        put_value("msg", msg);
        if (msg == WM_SIZE || msg == 0x1C || msg == 0x06 || msg == 0x07 || msg == 0x08 || msg == 0x7E || msg == 0x31F) {
            put_value("wparam", msg == 0x07 || msg == 0x08 ? wparam != 0 : wparam);
            put_value("lparam", msg == 0x1C || msg == 0x06 ? lparam != 0 : (DWORD)lparam);
        }
        if (msg == 0x46 || msg == 0x47) {
            const DWORD *place = (const DWORD *)lparam;
            put_value("top", place[1] == 0);
            put_words(place + 2, 5);
        }
        if (msg == 0x7C || msg == 0x7D) {
            const DWORD *styles = (const DWORD *)lparam;
            put_value("which", wparam);
            put_words(styles, 2);
        }
        done();
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void pump(void) {
    MSG msg;
    put(" posted");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.message < 0xC000u && msg.hwnd == window && msg.message != 0x0100u && msg.message != 0x0101u && !of_mouse(msg.message)) {
            put_value("msg", msg.message);
        }
        DispatchMessageA(&msg);
    }
    done();
}

static void shape(void *chain) {
    static DWORD desc[20];
    RECT client, frame;
    DWORD full = 0xCC;
    void *output = (void *)0x11;
    put(" shape");
    put_value("hr", SLOT(GET_FULL, chain, SWAP_CHAIN3_GET_FULLSCREEN_STATE)(chain, &full, &output));
    put_value("full", full);
    put_value("output", output != NULL);
    if (output != NULL && output != (void *)0x11) {
        SLOT(COUNT, output, RELEASE)(output);
    }
    GetClientRect(window, &client);
    GetWindowRect(window, &frame);
    put_words((const DWORD *)&client, 4);
    put_words((const DWORD *)&frame, 4);
    put_value("style", (DWORD)GetWindowLongA(window, -16));
    put_value("ex", (DWORD)GetWindowLongA(window, -20));
    fill(desc, sizeof desc, 0xCC);
    put_value("desc", SLOT(GET, chain, SWAP_CHAIN3_GET_DESC)(chain, desc));
    desc[11] = desc[11] == (DWORD)window;
    put_words(desc, 15);
    done();
}

static void call(const char *name, DWORD answer) {
    put(name);
    put_value("hr", answer);
    done();
}

static void drive(void *chain) {
    void *output = NULL;
    DWORD answer = SLOT(GET, chain, SWAP_CHAIN3_GET_CONTAINING_OUTPUT)(chain, &output);
    call("containing", answer);
    if (answer == 0) {
        SLOT(COUNT, output, RELEASE)(output);
    }
    shape(chain);
    SetLastError(1234u);
    call("on", SLOT(SET_FULL, chain, SWAP_CHAIN3_SET_FULLSCREEN_STATE)(chain, 1, NULL));
    put_value("error", GetLastError());
    done();
    pump();
    shape(chain);
    {
        DWORD full = 0xCC;
        call("only.full", SLOT(GET_FULL, chain, SWAP_CHAIN3_GET_FULLSCREEN_STATE)(chain, &full, NULL));
        put_value("full", full);
        done();
    }
    call("present", SLOT(PRESENT, chain, SWAP_CHAIN3_PRESENT)(chain, 0, 0));
    pump();
    call("resize", SLOT(RESIZE, chain, SWAP_CHAIN3_RESIZE_BUFFERS)(chain, 0, 0, 0, 0, 0));
    pump();
    shape(chain);
    call("present", SLOT(PRESENT, chain, SWAP_CHAIN3_PRESENT)(chain, 0, 0));
    call("on.again", SLOT(SET_FULL, chain, SWAP_CHAIN3_SET_FULLSCREEN_STATE)(chain, 1, NULL));
    pump();
    leaving = 1;
    call("off", SLOT(SET_FULL, chain, SWAP_CHAIN3_SET_FULLSCREEN_STATE)(chain, 0, NULL));
    pump();
    leaving = 0;
    shape(chain);
    call("present", SLOT(PRESENT, chain, SWAP_CHAIN3_PRESENT)(chain, 0, 0));
}

/* 全画面の切り替えの答えは前面かどうかで変わる (前面でないと DXGI_ERROR_NOT_CURRENTLY_AVAILABLE) ので、前面にする。 */
static void front(void) {
    take_last_input();
    SetForegroundWindow(window);
}

static void on_adapter(void *adapter) {
    static const DWORD levels[] = {0xB100, 0xB000, 0xA100, 0xA000};
    static const CHAIN desc = {0, 0, 0x1C, 0, 1, 0, 0x20, 2, 0, 0, 0, 0};
    static LEGACY legacy;
    DWORD level = 0, answer;
    void *chain = NULL;
    answer = D3D11CreateDevice(adapter, 0, NULL, 0, levels, 4, 7, &device, &level, &context);
    call("device", answer);
    if (answer != 0) {
        return;
    }
    window = CreateWindowExA(0, "full", "full", 0x00CF0000u, 10, 10, 206, 109, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(window, 5);
    front();
    listening = 0;
    pump();
    listening = 1;
    answer = SLOT(CREATE_FOR_HWND, factory, FACTORY2_CREATE_SWAP_CHAIN_FOR_HWND)(factory, device, window, &desc, NULL, NULL, &chain);
    call("chain", answer);
    if (answer == 0) {
        drive(chain);
        SLOT(COUNT, chain, RELEASE)(chain);
    }
    listening = 0;
    DestroyWindow(window);
    window = CreateWindowExA(0, "full", "full", 0x00CF0000u, 10, 10, 206, 109, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(window, 5);
    front();
    pump();
    listening = 1;
    fill(&legacy, sizeof legacy, 0);
    legacy.width = 640;
    legacy.height = 480;
    legacy.format = 0x1C;
    legacy.samples = 1;
    legacy.usage = 0x20;
    legacy.buffers = 1;
    legacy.window = window;
    chain = NULL;
    answer = SLOT(CREATE_LEGACY, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, device, &legacy, &chain);
    call("legacy", answer);
    if (chain != NULL) {
        pump();
        shape(chain);
        call("present", SLOT(PRESENT, chain, SWAP_CHAIN3_PRESENT)(chain, 0, 0));
        pump();
        shape(chain);
        leaving = 1;
        call("off", SLOT(SET_FULL, chain, SWAP_CHAIN3_SET_FULLSCREEN_STATE)(chain, 0, NULL));
        pump();
        leaving = 0;
        shape(chain);
        SLOT(COUNT, chain, RELEASE)(chain);
    }
    listening = 0;
    DestroyWindow(window);
    window = CreateWindowExA(0, "full", "full", 0x00CF0000u, 10, 10, 206, 109, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(window, 5);
    front();
    pump();
    listening = 1;
    {
        static const DWORD full[5] = {60, 1, 0, 0, 0};
        static void *made_device, *made_context;
        static LEGACY both;
        chain = NULL;
        answer = SLOT(CREATE_FOR_HWND, factory, FACTORY2_CREATE_SWAP_CHAIN_FOR_HWND)(factory, device, window, &desc, full, NULL, &chain);
        call("hwnd.full", answer);
        if (chain != NULL) {
            pump();
            shape(chain);
            leaving = 1;
            call("off", SLOT(SET_FULL, chain, SWAP_CHAIN3_SET_FULLSCREEN_STATE)(chain, 0, NULL));
            pump();
            leaving = 0;
            SLOT(COUNT, chain, RELEASE)(chain);
        }
        both = legacy;
        both.window = window;
        chain = NULL;
        answer = D3D11CreateDeviceAndSwapChain(adapter, 0, NULL, 0, levels, 4, 7, &both, &chain, &made_device, &level, &made_context);
        call("both.full", answer);
        put_value("device", made_device != NULL);
        put_value("context", made_context != NULL);
        done();
        if (chain != NULL) {
            pump();
            shape(chain);
            leaving = 1;
            call("off", SLOT(SET_FULL, chain, SWAP_CHAIN3_SET_FULLSCREEN_STATE)(chain, 0, NULL));
            pump();
            leaving = 0;
            SLOT(COUNT, chain, RELEASE)(chain);
        }
        if (made_context != NULL) {
            SLOT(COUNT, made_context, RELEASE)(made_context);
        }
        if (made_device != NULL) {
            SLOT(COUNT, made_device, RELEASE)(made_device);
        }
    }
    listening = 0;
    DestroyWindow(window);
    SLOT(COUNT, context, RELEASE)(context);
    SLOT(COUNT, device, RELEASE)(device);
}

void entry(void) {
    static WNDCLASSA wc;
    void *adapter = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "full";
    RegisterClassA(&wc);
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    for (i = 0; SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS1)(factory, i, &adapter) == 0; i++) {
        if (i == 0) {
            on_adapter(adapter);
        }
        SLOT(COUNT, adapter, RELEASE)(adapter);
    }
    leave_keyboard_last();
    ExitProcess(42);
}
