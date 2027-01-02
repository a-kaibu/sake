/*
 * 実際のアプリが使う user32 の関数の答え: クリップボードの形式名とキーボード配列名の W 版、前面の許可、NotifyWinEvent、
 * 重ねるウィンドウの指定 (user32)。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;

IMPORT UINT WINAPI RegisterClipboardFormatW(const unsigned short *name);
IMPORT int WINAPI GetClipboardFormatNameW(UINT format, unsigned short *name, int count);
IMPORT BOOL WINAPI GetKeyboardLayoutNameW(unsigned short *name);
IMPORT BOOL WINAPI AllowSetForegroundWindow(DWORD process);
IMPORT void WINAPI NotifyWinEvent(DWORD event, HWND hwnd, LONG object, LONG child);
IMPORT BOOL WINAPI SetLayeredWindowAttributes(HWND hwnd, DWORD key, BYTE alpha, DWORD flags);
IMPORT BOOL WINAPI GetLayeredWindowAttributes(HWND hwnd, DWORD *key, BYTE *alpha, DWORD *flags);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HWND WINAPI GetDesktopWindow(void);

#define MARK 1234

static unsigned short wide[64];

#define ASK(name, call)                     \
    do {                                    \
        DWORD result_, error_;              \
        SetLastError(MARK);                 \
        result_ = (DWORD)(call);            \
        error_ = GetLastError();            \
        line(name, result_);                \
        line(" error", error_);             \
    } while (0)

static void units(const char *name) {
    DWORD i;
    for (i = 0; i < 12; i++) {
        line(name, wide[i]);
    }
}

static void fill(void) {
    DWORD i;
    for (i = 0; i < 64; i++) {
        wide[i] = 0x7E7E;
    }
}

static void layered(HWND hwnd) {
    DWORD key = 0xCCCCCCCCu, flags = 0xCCCCCCCCu;
    BYTE alpha = 0xCC;
    ASK(" get", GetLayeredWindowAttributes(hwnd, &key, &alpha, &flags));
    line(" key", key);
    line(" alpha", alpha);
    line(" flags", flags);
}

void entry(void) {
    static const unsigned short NAME[] = {'s', 'a', 'k', 'e', '-', 'n', 'a', 'm', 'e', 0};
    static const int COUNTS[8] = {64, 10, 9, 5, 2, 1, 0, -1};
    WNDCLASSA wc = {0};
    HWND plain, layer, child;
    UINT format;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("appask: start\r\n");
    format = RegisterClipboardFormatW(NAME);
    for (i = 0; i < 8; i++) {
        line("count", (DWORD)COUNTS[i]);
        fill();
        ASK(" name", GetClipboardFormatNameW(format, wide, COUNTS[i]));
        units(" unit");
    }
    fill();
    ASK("name.predefined", GetClipboardFormatNameW(1, wide, 64));
    line(" unit", wide[0]);
    ASK("name.unregistered", GetClipboardFormatNameW(0xC7FF, wide, 64));
    ASK("name.zero", GetClipboardFormatNameW(0, wide, 64));
    ASK("name.low", GetClipboardFormatNameW(0xBFFF, wide, 64));
    fill();
    ASK("layout", GetKeyboardLayoutNameW(wide));
    units(" unit");
    ASK("allow.self", AllowSetForegroundWindow(GetCurrentProcessId()));
    ASK("allow.any", AllowSetForegroundWindow(0xFFFFFFFFu));
    ASK("allow.zero", AllowSetForegroundWindow(0));
    ASK("allow.none", AllowSetForegroundWindow(0x7FFFFFF0u));

    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "appask";
    RegisterClassA(&wc);
    plain = CreateWindowExA(0, "appask", "p", 0x00CF0000u, 10, 10, 100, 80, NULL, NULL, GetModuleHandleA(NULL), NULL);
    layer = CreateWindowExA(0x00080000u, "appask", "l", 0x00CF0000u, 10, 10, 100, 80, NULL, NULL, GetModuleHandleA(NULL), NULL);
    child = CreateWindowExA(0, "appask", "c", 0x50000000u, 0, 0, 10, 10, plain, NULL, GetModuleHandleA(NULL), NULL);
    SetLastError(MARK);
    NotifyWinEvent(0x8005, plain, -4, 0);
    line("notify.error", GetLastError());
    SetLastError(MARK);
    NotifyWinEvent(0x8005, NULL, -4, 0);
    line("notify.null.error", GetLastError());
    SetLastError(MARK);
    NotifyWinEvent(0x8005, (HWND)0x1234, -4, 0);
    line("notify.stray.error", GetLastError());

    put("layered: new\r\n");
    layered(layer);
    ASK("set.plain", SetLayeredWindowAttributes(plain, 0, 128, 2));
    ASK("set.child", SetLayeredWindowAttributes(child, 0, 128, 2));
    ASK("set.null", SetLayeredWindowAttributes(NULL, 0, 128, 2));
    ASK("set.stray", SetLayeredWindowAttributes((HWND)0x1234, 0, 128, 2));
    ASK("set.desktop", SetLayeredWindowAttributes(GetDesktopWindow(), 0, 128, 2));
    ASK("set.alpha", SetLayeredWindowAttributes(layer, 0x00112233, 128, 2));
    layered(layer);
    ASK("set.key", SetLayeredWindowAttributes(layer, 0x00445566, 7, 1));
    layered(layer);
    ASK("set.both", SetLayeredWindowAttributes(layer, 0xFF778899u, 9, 3));
    layered(layer);
    ASK("set.none", SetLayeredWindowAttributes(layer, 0x00010203, 11, 0));
    layered(layer);
    ASK("set.flags", SetLayeredWindowAttributes(layer, 0x00010203, 11, 4));
    layered(layer);
    ASK("get.plain", GetLayeredWindowAttributes(plain, NULL, NULL, NULL));
    ASK("get.null.all", GetLayeredWindowAttributes(layer, NULL, NULL, NULL));
    ASK("get.stray", GetLayeredWindowAttributes((HWND)0x1234, NULL, NULL, NULL));
    SetWindowLongA(layer, -20, 0);
    put("layered: removed\r\n");
    layered(layer);
    SetWindowLongA(layer, -20, 0x00080000);
    put("layered: again\r\n");
    layered(layer);
    put("appask: end\r\n");
    ExitProcess(42);
}
