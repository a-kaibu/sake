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

typedef struct {
    DWORD size;
    HWND window;
    UINT id;
    unsigned char guid[16];
} IDENTIFIER;

IMPORT BOOL WINAPI Shell_NotifyIconA(DWORD message, DATA *data);
IMPORT BOOL WINAPI Shell_NotifyIconW(DWORD message, void *data);
IMPORT long WINAPI Shell_NotifyIconGetRect(const IDENTIFIER *identifier, long *rect);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT BOOL WINAPI DestroyWindow(HWND window);
typedef struct {
    UINT style;
    long(WINAPI *procedure)(HWND window, UINT message, DWORD wparam, long lparam);
    int class_extra;
    int window_extra;
    HANDLE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    const char *menu;
    const char *name;
} CLASS;

IMPORT unsigned short WINAPI RegisterClassA(const CLASS *made);
IMPORT long WINAPI DefWindowProcA(HWND window, UINT message, DWORD wparam, long lparam);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex, const char *name, const char *title, DWORD style, int x, int y, int width, int height, HWND parent, HANDLE menu, HANDLE instance, void *param);

#define MARK 1234u

static DATA data;

static long WINAPI procedure(HWND window, UINT message, DWORD wparam, long lparam) {
    return DefWindowProcA(window, message, wparam, lparam);
}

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

static void wide(const char *name, DWORD message, void *given) {
    BOOL made;
    DWORD error;
    SetLastError(MARK);
    made = Shell_NotifyIconW(message, given);
    error = GetLastError();
    put(name);
    put(" ");
    put_hex((DWORD)made);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void rect(const char *name, const IDENTIFIER *identifier) {
    long place[4];
    long made;
    DWORD error;
    SetLastError(MARK);
    made = Shell_NotifyIconGetRect(identifier, place);
    error = GetLastError();
    put(name);
    put(" ");
    put_hex((DWORD)made);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    static IDENTIFIER identifier;
    HWND window;
    HWND other;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    {
        static CLASS made;
        made.procedure = procedure;
        made.name = "tray";
        line("class", RegisterClassA(&made) != 0);
    }
    window = CreateWindowExA(0, "tray", "tray", 0, 0, 0, 10, 10, 0, 0, 0, 0);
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
    data.window = window;
    data.id = 7;
    data.flags = 0;
    notify("bare.add", 0, &data);
    notify("bare.delete", 2, &data);
    other = CreateWindowExA(0, "tray", "other", 0, 0, 0, 10, 10, 0, 0, 0, 0);
    data.flags = 1;
    notify("pair.first", 0, &data);
    data.window = other;
    notify("pair.second_window", 0, &data);
    notify("pair.delete_second", 2, &data);
    data.window = window;
    notify("pair.delete_first", 2, &data);
    wide("wide.add", 0, &data);
    notify("wide.then_ansi_modify", 1, &data);
    wide("wide.delete", 2, &data);
    wide("wide.delete_again", 2, &data);
    wide("wide.null", 0, 0);
    data.window = other;
    notify("destroyed.add", 0, &data);
    DestroyWindow(other);
    SetLastError(MARK);
    notify("destroyed.modify", 1, &data);
    notify("destroyed.delete", 2, &data);
    data.window = GetDesktopWindow();
    notify("desktop.add", 0, &data);
    notify("desktop.delete", 2, &data);

    for (i = 0; i < 16; i++) {
        data.guid[i] = (unsigned char)(0x40 + i);
        identifier.guid[i] = data.guid[i];
    }
    data.window = window;
    data.id = 8;
    data.flags = 1 | 0x20;
    notify("guid.add", 0, &data);
    notify("guid.add_again", 0, &data);
    data.id = 9;
    notify("guid.modify_other_id", 1, &data);
    data.flags = 1;
    data.id = 8;
    notify("guid.modify_by_id", 1, &data);
    identifier.size = sizeof(IDENTIFIER);
    data.flags = 0x20;
    notify("guid.delete", 2, &data);
    notify("guid.delete_again", 2, &data);

    for (i = 0; i < 16; i++) {
        identifier.guid[i] = 0;
    }
    identifier.window = window;
    identifier.id = 1;
    rect("rect.missing", &identifier);
    identifier.size = 0;
    rect("rect.size_zero", &identifier);
    identifier.size = sizeof(IDENTIFIER);
    identifier.window = 0;
    rect("rect.window_null", &identifier);
    rect("rect.null", 0);
    ExitProcess(42);
}
