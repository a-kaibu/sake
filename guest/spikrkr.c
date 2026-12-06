/*
 * 吉里吉里2 の起動と同じ順の user32 の関数の後の、最初の SPI_GETICONTITLELOGFONT と SPI_GETNONCLIENTMETRICS
 * (SystemParametersInfoA) の最後のエラー。吉里吉里2 は最初の SystemParametersInfoA (0x68) の後に LoadCursorA を
 * 22 回 (システムのカーソルと、実行ファイルの資源の番号 32761 から 32767 のカーソル)、GetKeyboardLayout(0)、GetDC(NULL)
 * と ReleaseDC、EnumDisplayMonitors (DC も範囲も無し) を呼び、SPI_GETICONTITLELOGFONT (uiParam 60) と
 * SPI_GETNONCLIENTMETRICS (uiParam 0、cbSize 340) を読む (資源は guest/spikrkr.rc)。
 *
 * 各行の前に最後のエラーを 1234 にし、答えと最後のエラーを書く。
 */
#include "out.h"

IMPORT BOOL WINAPI SystemParametersInfoA(unsigned action, unsigned param, void *out, unsigned flags);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT int WINAPI GetKeyboardType(int which);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT int WINAPI LoadStringA(HANDLE instance, DWORD id, char *buffer, int size);
IMPORT HANDLE WINAPI GetDC(HANDLE hwnd);
IMPORT int WINAPI ReleaseDC(HANDLE hwnd, HANDLE dc);
IMPORT HANDLE WINAPI LoadIconA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadCursorA(HANDLE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetKeyboardLayout(DWORD thread);
IMPORT BOOL WINAPI EnumDisplayMonitors(HANDLE dc, const void *clip, BOOL(WINAPI *proc)(HANDLE, HANDLE, void *, LONG), LONG data);

#define MARK 1234u

static unsigned char buffer[400];

/* 吉里吉里2 の LoadCursorA の順 (0 はシステム、1 は実行ファイルの資源)。 */
static const struct {
    int module;
    unsigned id;
} cursors[] = {
    {0, 0x7F00}, {0, 0x7F86}, {1, 0x7FF9}, {0, 0x7F8B}, {0, 0x7F8A}, {0, 0x7F88}, {1, 0x7FFA}, {1, 0x7FFB},
    {1, 0x7FFC}, {1, 0x7FFD}, {1, 0x7FFF}, {1, 0x7FFE}, {0, 0x7F02}, {0, 0x7F04}, {0, 0x7F84}, {0, 0x7F82},
    {0, 0x7F85}, {0, 0x7F83}, {0, 0x7F80}, {0, 0x7F01}, {0, 0x7F03}, {0, 0x7F00},
};

static BOOL WINAPI monitor(HANDLE handle, HANDLE dc, void *rect, LONG data) {
    (void)handle;
    (void)dc;
    (void)rect;
    (void)data;
    return TRUE;
}

static void spi(const char *name, unsigned action, unsigned param, DWORD size) {
    BOOL got;
    int i;
    for (i = 0; i < 400; i++) {
        buffer[i] = 0;
    }
    buffer[0] = (unsigned char)size;
    buffer[1] = (unsigned char)(size >> 8);
    SetLastError(MARK);
    got = SystemParametersInfoA(action, param, buffer, 0);
    put(name);
    put("=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    unsigned i;
    HANDLE self = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetKeyboardType(0);
    LoadStringA(self, 0xFF44, (char *)buffer, 400);
    GetSystemMetrics(0x4A);
    GetSystemMetrics(0x2A);
    ReleaseDC(NULL, GetDC(NULL));
    ReleaseDC(NULL, GetDC(NULL));
    LoadIconA(NULL, (LPCSTR)0x7F00);
    LoadStringA(self, 0xFF44, (char *)buffer, 400);
    GetSystemMetrics(0x13);
    GetSystemMetrics(0x4B);
    spi("first.0x68", 0x68, 0, 0);
    for (i = 0; i < sizeof(cursors) / sizeof(cursors[0]); i++) {
        SetLastError(MARK);
        if (LoadCursorA(cursors[i].module ? self : NULL, (LPCSTR)cursors[i].id) == NULL) {
            line("cursor.missing", cursors[i].id);
        }
    }
    GetKeyboardLayout(0);
    ReleaseDC(NULL, GetDC(NULL));
    EnumDisplayMonitors(NULL, NULL, monitor, 0);
    spi("iconfont.60", 0x1F, 60, 0);
    spi("nonclient.param0.340", 0x29, 0, 340);
    spi("nonclient.again", 0x29, 0, 340);
    ExitProcess(42);
}
