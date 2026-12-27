/*
 * 状態を尋ねるか小さな指定をする user32 の関数の答えと最後のエラー (user32)。
 */
#include "out.h"
#include "user.h"
#include "input.h"

IMPORT BOOL WINAPI MessageBeep(UINT type);
IMPORT BOOL WINAPI IsImmersiveProcess(HANDLE process);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI TranslateMDISysAccel(HWND client, MSG *msg);
IMPORT BOOL WINAPI IsMouseInPointerEnabled(void);
IMPORT BOOL WINAPI ChangeWindowMessageFilterEx(HWND hwnd, UINT message, DWORD action, DWORD *change);
IMPORT BOOL WINAPI GetPointerType(DWORD id, DWORD *type);

#define MARK 1234

static void answer(const char *name, BOOL result) {
    DWORD error = GetLastError();
    line(name, (DWORD)result);
    line(" error", error);
}

static void filter(const char *name, HWND hwnd, UINT message, DWORD action, DWORD size) {
    DWORD change[2] = {size, 0xCCCCCCCCu};
    BOOL result;
    SetLastError(MARK);
    result = ChangeWindowMessageFilterEx(hwnd, message, action, size == 0 ? NULL : change);
    answer(name, result);
    line(" status", change[1]);
}

void entry(void) {
    static const UINT BEEPS[5] = {0, 0x10, 0x40, 0xFFFFFFFFu, 0x1234};
    WNDCLASSA wc = {0};
    HWND hwnd;
    MSG msg = {0};
    DWORD type, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("userask: start\r\n");
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "userask";
    RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, "userask", "u", 0x00CF0000u, 10, 10, 100, 80, NULL, NULL, GetModuleHandleA(NULL), NULL);

    for (i = 0; i < 5; i++) {
        /* 最後のエラーは音の装置の有無で変わる (装置の無い CI の Windows は ERROR_NOT_SUPPORTED) ので記録しない。 */
        line("beep", BEEPS[i]);
        line(" result", (DWORD)MessageBeep(BEEPS[i]));
    }
    SetLastError(MARK);
    answer("immersive", IsImmersiveProcess(GetCurrentProcess()));
    SetLastError(MARK);
    answer("immersive.null", IsImmersiveProcess(NULL));
    msg.hwnd = hwnd;
    msg.message = 0x100;
    SetLastError(MARK);
    answer("mdi.accel", TranslateMDISysAccel(NULL, &msg));
    SetLastError(MARK);
    answer("mouse.in.pointer", IsMouseInPointerEnabled());

    filter("filter.allow", hwnd, 0x400, 1, 8);
    filter("filter.allow.again", hwnd, 0x400, 1, 8);
    filter("filter.disallow", hwnd, 0x400, 2, 8);
    filter("filter.disallow.again", hwnd, 0x400, 2, 8);
    filter("filter.reset", hwnd, 0x400, 0, 8);
    filter("filter.nostruct", hwnd, 0x401, 1, 0);
    filter("filter.size", hwnd, 0x400, 1, 4);
    filter("filter.action", hwnd, 0x400, 3, 8);
    filter("filter.window", NULL, 0x400, 1, 8);
    filter("filter.wide", hwnd, 0x12345, 1, 8);

    for (i = 0; i < 4; i++) {
        static const DWORD IDS[4] = {1, 0, 2, 12345};
        type = 0xCCCCCCCCu;
        SetLastError(MARK);
        line("pointer", IDS[i]);
        answer(" result", GetPointerType(IDS[i], &type));
        line(" type", type);
    }
    SetLastError(MARK);
    answer("pointer.null", GetPointerType(1, NULL));
    put("userask: end\r\n");
    ExitProcess(42);
}
