/*
 * 出力のある最初のアダプタの装置と画面へ出す鎖 (体験版 35b2 の Unity が最初のアダプタで画面を開く順)。
 *
 * - 0 番のアダプタの出力があるか、装置と鎖を作れるか。
 * - 窓が画面の中にあるときの GetContainingOutput の答え、出力の名前・持ち主・参照の数。
 * - 同じ大きさの ResizeTarget、SetFullscreenState(0)、ResizeBuffers、Present。
 *
 * アダプタの名前や番号と画面の大きさは機械ごとに違うので書かない。
 */
#include "user.h"
#include "d3d11.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

/* DXGI_SWAP_CHAIN_DESC1。 */
typedef struct {
    DWORD width, height, format, stereo, samples, quality, usage, buffers, scaling, effect, alpha, flags;
} CHAIN;

typedef DWORD(WINAPI *CREATE_CHAIN)(void *factory, void *device, HWND hwnd, const CHAIN *desc, const DWORD *full, void *output, void **chain);
typedef DWORD(WINAPI *GET_BY)(void *object, const IID *iid, void **out);
typedef DWORD(WINAPI *TWO_WORDS)(void *object, DWORD first, DWORD second);
typedef DWORD(WINAPI *SET_FULL)(void *chain, DWORD full, void *output);
typedef DWORD(WINAPI *RESIZE)(void *chain, DWORD buffers, DWORD width, DWORD height, DWORD format, DWORD flags);
typedef DWORD(WINAPI *RETARGET)(void *chain, const DWORD *mode);

static void *factory, *adapter;

static void containing(const char *name, void *made) {
    static DWORD desc[24];
    void *output = (void *)0x11, *again = NULL, *parent = NULL;
    DWORD answer, chains = count(made), adapters = count(adapter), factories = count(factory);
    SetLastError(1234u);
    answer = SLOT(GET, made, SWAP_CHAIN3_GET_CONTAINING_OUTPUT)(made, &output);
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    put_value("null", output == NULL);
    if (answer == 0) {
        put_value("count", count(output));
        put_value("chain", count(made) - chains);
        put_value("adapter", count(adapter) - adapters);
        put_value("factory", count(factory) - factories);
        put_value("again", SLOT(GET, made, SWAP_CHAIN3_GET_CONTAINING_OUTPUT)(made, &again));
        put_value("same", again == output);
        SLOT(COUNT, again, RELEASE)(again);
        put_value("parent", SLOT(GET_BY, output, FACTORY2_GET_PARENT)(output, &IID_DXGI_ADAPTER, &parent));
        put_value("same", parent == adapter);
        SLOT(COUNT, parent, RELEASE)(parent);
        put_value("desc", SLOT(GET, output, OUTPUT_GET_DESC)(output, desc));
        {
            /* 名前 (ASCII の UTF-16) を 1 バイトの文字に詰める。 */
            static char name[33];
            DWORD i;
            for (i = 0; i < 32; i++) {
                name[i] = ((const char *)desc)[i * 2];
            }
            put(" ");
            put(name);
        }
        put_value("release", SLOT(COUNT, output, RELEASE)(output));
    }
    done();
}

static void present(const char *name, void *made) {
    DWORD answer;
    SetLastError(1234u);
    answer = SLOT(TWO_WORDS, made, SWAP_CHAIN3_PRESENT)(made, 0, 0);
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    done();
}

void entry(void) {
    static const DWORD LEVELS[] = {0xB100, 0xB000, 0xA100, 0xA000};
    static const CHAIN GOOD = {190, 70, 0x1C, 0, 1, 0, 0x30, 1, 0, 0, 0, 0};
    static const DWORD FULL[5] = {0, 1, 0, 0, 1}, MODE[7] = {190, 70, 0, 1, 0x1C, 0, 0};
    static WNDCLASSA wc;
    void *output = NULL, *made = NULL;
    DWORD level = 0, answer, i;
    HWND window;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11output: start\r\n");
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    line("adapter", SLOT(ENUM, factory, FACTORY2_ENUM_ADAPTERS)(factory, 0, &adapter));
    answer = SLOT(ENUM, adapter, ADAPTER2_ENUM_OUTPUTS)(adapter, 0, &output);
    line("output", answer);
    if (answer == 0) {
        SLOT(COUNT, output, RELEASE)(output);
    }
    line("device", D3D11CreateDevice(adapter, 0, NULL, 1, LEVELS, 4, 7, &device, &level, &context));
    line("level", level);
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "output";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "output", "output", 0x00CA0000u, 0, 0, 206, 109, NULL, NULL, wc.instance, NULL);
    for (i = 0; i < 2; i++) {
        answer = SLOT(CREATE_CHAIN, factory, FACTORY2_CREATE_SWAP_CHAIN_FOR_HWND)(factory, device, window, &GOOD, FULL, NULL, &made);
        line("chain", answer);
        if (answer != 0) {
            break;
        }
        containing(i == 0 ? "hidden" : "shown", made);
        SetLastError(1234u);
        line("target", SLOT(RETARGET, made, SWAP_CHAIN3_RESIZE_TARGET)(made, MODE));
        line("error", GetLastError());
        line("windowed", SLOT(SET_FULL, made, SWAP_CHAIN3_SET_FULLSCREEN_STATE)(made, 0, NULL));
        line("error", GetLastError());
        line("resize", SLOT(RESIZE, made, SWAP_CHAIN3_RESIZE_BUFFERS)(made, 1, 190, 70, 0x1C, 0));
        line("error", GetLastError());
        present("present", made);
        line("release", SLOT(COUNT, made, RELEASE)(made));
        SLOT(COUNT, context, CONTEXT2_FLUSH)(context);
        ShowWindow(window, 5);
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
    }
    put("d3d11output: end\r\n");
    ExitProcess(42);
}
