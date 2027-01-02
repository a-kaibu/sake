/*
 * 実際のアプリが使う user32 の関数の答え: クリップボードの形式名とキーボード配列名の W 版、NotifyWinEvent (user32)。
 */
#include "out.h"
#include "user.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT UINT WINAPI RegisterClipboardFormatW(const unsigned short *name);
IMPORT int WINAPI GetClipboardFormatNameW(UINT format, unsigned short *name, int count);
IMPORT BOOL WINAPI GetKeyboardLayoutNameW(unsigned short *name);
IMPORT void WINAPI NotifyWinEvent(DWORD event, HWND hwnd, LONG object, LONG child);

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

void entry(void) {
    static const unsigned short NAME[] = {'s', 'a', 'k', 'e', '-', 'n', 'a', 'm', 'e', 0};
    static const int COUNTS[8] = {64, 10, 9, 5, 2, 1, 0, -1};
    WNDCLASSA wc = {0};
    HWND plain;
    UINT format;
    DWORD i;
    GetSystemMetrics(0);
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
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "appask";
    RegisterClassA(&wc);
    plain = CreateWindowExA(0, "appask", "p", 0x00CF0000u, 10, 10, 100, 80, NULL, NULL, GetModuleHandleA(NULL), NULL);
    SetLastError(MARK);
    NotifyWinEvent(0x8005, plain, -4, 0);
    line("notify.error", GetLastError());
    SetLastError(MARK);
    NotifyWinEvent(0x8005, NULL, -4, 0);
    line("notify.null.error", GetLastError());
    SetLastError(MARK);
    NotifyWinEvent(0x8005, (HWND)0x1234, -4, 0);
    line("notify.stray.error", GetLastError());

    put("appask: end\r\n");
    ExitProcess(42);
}
