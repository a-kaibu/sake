/*
 * x64 の SystemParametersInfoA と SystemParametersInfoW。Notepad++ が起動で呼ぶ、ホイールの行数・非クライアント領域の寸法・
 * アイコンの題の書体・作業領域を尋ねる。最初の呼び出しと後の呼び出しの最後のエラーも出す。
 */
#include "out.h"

typedef unsigned int UINT;

IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *out_value, UINT flags);
IMPORT BOOL WINAPI SystemParametersInfoW(UINT action, UINT param, void *out_value, UINT flags);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT void WINAPI SetLastError(DWORD error);

static unsigned char buffer[1024];

static void asked(const char *name, BOOL ok) {
    DWORD error = GetLastError();
    put(name);
    put("\r\n");
    line(" ok", (DWORD)ok);
    line(" error", error);
    SetLastError(0x55u);
}

static DWORD word(int at) {
    return *(const DWORD *)(buffer + at);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("width", GetSystemMetrics(0) > 0);
    SetLastError(0x55u);
    asked("wheel", SystemParametersInfoW(0x68u, 0, buffer, 0));
    line(" lines", word(0));
    *(DWORD *)buffer = 504u;
    asked("nonclient", SystemParametersInfoW(0x29u, 504u, buffer, 0));
    for (int at = 4; at < 24; at += 4) {
        line(" metric", word(at));
    }
    asked("icon_font", SystemParametersInfoW(0x1fu, 92u, buffer, 0));
    line(" height", word(0));
    line(" weight", word(16));
    asked("work", SystemParametersInfoW(0x30u, 0, buffer, 0));
    line(" right", word(8) > 0);
    asked("wheel_a", SystemParametersInfoA(0x68u, 0, buffer, 0));
    line(" lines", word(0));
    ExitProcess(42);
}
