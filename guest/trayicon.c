/*
 * 通知領域のアイコン (shell32 の Shell_NotifyIcon と Shell_NotifyIconGetRect)。戻り値と最後のエラー、
 * 窓へ届くメッセージを書く。
 */
#include "out.h"

typedef unsigned int UINT;
typedef void *HWND;

typedef struct {
    DWORD size;
    HWND window;
    UINT id;
    UINT flags;
    UINT message;
    HANDLE icon;
    char tip[128];
    DWORD state;
    DWORD state_mask;
    char info[256];
    UINT version;
    char title[64];
    DWORD info_flags;
    unsigned char guid[16];
    HANDLE balloon;
} DATA;

IMPORT BOOL WINAPI Shell_NotifyIconA(DWORD message, DATA *data);
IMPORT HWND WINAPI FindWindowA(const char *name, const char *title);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex, const char *name, const char *title, DWORD style, int x, int y, int width, int height, HWND parent, HANDLE menu, HANDLE instance, void *param);

#define MARK 1234u

static DATA data;

static void notify(const char *name, DWORD message, DATA *given) {
    BOOL made;
    DWORD error;
    SetLastError(MARK);
    made = Shell_NotifyIconA(message, given);
    error = GetLastError();
    put(name);
    put(" ");
    put_hex((DWORD)made);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("tray", FindWindowA("Shell_TrayWnd", 0) != 0);
    window = CreateWindowExA(0, "STATIC", "tray", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    line("window", window != 0);
    data.size = sizeof(DATA);
    line("size", data.size);
    data.window = window;
    data.id = 1;
    data.flags = 1 | 4;
    data.message = 0x401;
    data.tip[0] = 'a';
    notify("modify.before", 1, &data);
    notify("delete.before", 2, &data);
    notify("add", 0, &data);
    notify("add.again", 0, &data);
    notify("modify", 1, &data);
    data.version = 4;
    notify("version4", 4, &data);
    data.version = 3;
    notify("version3", 4, &data);
    data.version = 0;
    notify("version0", 4, &data);
    data.version = 9;
    notify("version9", 4, &data);
    notify("focus", 3, &data);
    notify("message5", 5, &data);
    data.id = 2;
    notify("modify.other", 1, &data);
    data.id = 1;
    data.flags = 0x10;
    data.info[0] = 'i';
    notify("balloon", 1, &data);
    data.flags = 1;
    notify("delete", 2, &data);
    notify("delete.again", 2, &data);
    data.size = 0;
    notify("size.zero", 0, &data);
    notify("size.zero.delete", 2, &data);
    data.size = 1;
    notify("size.one", 0, &data);
    notify("size.one.delete", 2, &data);
    data.size = 5000;
    notify("size.big", 0, &data);
    notify("size.big.delete", 2, &data);
    data.size = sizeof(DATA);
    data.window = 0;
    notify("window.null", 0, &data);
    notify("window.null.delete", 2, &data);
    data.window = (HWND)0x12345678;
    notify("window.garbage", 0, &data);
    notify("window.garbage.delete", 2, &data);
    notify("data.null", 0, 0);
    ExitProcess(42);
}
