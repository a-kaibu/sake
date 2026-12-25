/*
 * DirectInput 8 の装置の協調レベルの旗の答え (IDirectInputDevice8A::SetCooperativeLevel)。DISCL_EXCLUSIVE (1)・
 * DISCL_NONEXCLUSIVE (2)・DISCL_FOREGROUND (4)・DISCL_BACKGROUND (8)・DISCL_NOWINKEY (0x10) の組を、隠れたウィンドウと NULL の
 * ウィンドウで総当たりにし、知らない旗も足す。DISCL_EXCLUSIVE と DISCL_FOREGROUND だけの組 (5 と 0x15) は、取得したときの働きと
 * 合わせて測る組なので、ここでは呼ばない。
 *
 * - 旗: 答えと最後のエラー (前に MARK にする)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "dinput.h"

static const DWORD UNKNOWN[] = {0x20u, 0x26u, 0x2Au, 0x36u, 0x3Fu, 0x80000006u, 0xFFFFFFFFu};

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void level(void *device, HWND hwnd, DWORD flags) {
    HRESULT hr;
    DWORD error;
    SetLastError(MARK);
    hr = SLOT(device, 13, SETCOOP)(device, hwnd, flags);
    error = GetLastError();
    put("  ");
    put_hex(flags);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void levels(const char *name, void *device, HWND hwnd) {
    DWORD i;
    put(name);
    put("\r\n");
    for (i = 0; i < 0x20u; i++) {
        if ((i & 0xFu) != 5u) {
            level(device, hwnd, i);
        }
    }
    for (i = 0; i < sizeof UNKNOWN / sizeof UNKNOWN[0]; i++) {
        level(device, hwnd, UNKNOWN[i]);
    }
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance = GetModuleHandleA(NULL);
    HWND hwnd;
    void *input = NULL;
    void *device = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dinputlevel: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeInputLevel";
    RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, "SakeInputLevel", "level", WS_POPUP, 0, 0, 64, 64, NULL, NULL, instance, NULL);
    line("create", (DWORD)DirectInput8Create(instance, DIRECTINPUT_VERSION, &IID_DI8A, &input, NULL));
    line("device", (DWORD)SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, &device, NULL));
    levels("window", device, hwnd);
    levels("null", device, NULL);
    line("release", SLOT(device, 2, REFFN)(device));
    line("release_input", SLOT(input, 2, REFFN)(input));
    DestroyWindow(hwnd);
    put("dinputlevel: exit\r\n");
    ExitProcess(42);
}
