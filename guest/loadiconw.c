/*
 * LoadIconW・LoadCursorW の縦断シナリオ (資源は guest/loadiconw.rc)。体験版 9e38 は LoadIconW(実行ファイル, 101) と
 * LoadIconW・LoadCursorW(NULL, 32512) を呼ぶ。
 *
 * - LoadIconW・LoadCursorW(NULL, 番号) を guest/icons.c と同じ番号で: NULL か、最後のエラー、二度目の W・A の版と
 *   同じハンドルか。
 * - LoadIconW(実行ファイル, 番号 101・名前・小文字の名前・無い名前・無い番号)、同じ資源を A の版で読んだものとの一致。
 * - LoadCursorW(実行ファイル, アイコンの組の番号)。
 *
 * ハンドルの数値は書かず、在るか、どれと同じかだけを書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "userw.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);

#define MARK 1234u

typedef void *(WINAPI *LOAD_W)(HINSTANCE, LPCWSTR);
typedef void *(WINAPI *LOAD_A)(HINSTANCE, LPCSTR);

static void loaded(const char *kind, const char *name, DWORD id, void *first, DWORD error, void *again, void *ansi) {
    put(kind);
    put(".");
    if (name != NULL) {
        put(name);
    } else {
        put_hex(id);
    }
    put("=");
    put_hex(first != NULL);
    put(" error=");
    put_hex(error);
    put(" again=");
    put_hex(first == again);
    put(" ansi=");
    put_hex(first == ansi);
    put("\r\n");
}

static void number(const char *kind, LOAD_W wide, LOAD_A ansi, HINSTANCE module, DWORD id) {
    void *first;
    void *again;
    DWORD error;
    SetLastError(MARK);
    first = wide(module, (LPCWSTR)id);
    error = GetLastError();
    again = wide(module, (LPCWSTR)id);
    loaded(kind, NULL, id, first, error, again, ansi(module, (LPCSTR)id));
}

static void named(const char *kind, LOAD_W wide, LOAD_A ansi, HINSTANCE module, LPCWSTR name, LPCSTR same) {
    void *first;
    void *again;
    DWORD error;
    SetLastError(MARK);
    first = wide(module, name);
    error = GetLastError();
    again = wide(module, name);
    loaded(kind, same, 0, first, error, again, ansi(module, same));
}

void entry(void) {
    static const DWORD CURSORS[] = {0, 1, 32511, 32512, 32513, 32514, 32515, 32516, 32517, 32631, 32640, 32641, 32642, 32643,
                                    32644, 32645, 32646, 32647, 32648, 32649, 32650, 32651, 32652, 32671, 32672, 0xFFFF};
    static const DWORD ICONS[] = {0, 1, 32511, 32512, 32513, 32514, 32515, 32516, 32517, 32518, 32519, 32640, 0xFFFF};
    HINSTANCE self;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadiconw: start\r\n");
    self = GetModuleHandleW(NULL);
    number("exe_icon", LoadIconW, LoadIconA, self, 101);
    named("exe_icon", LoadIconW, LoadIconA, self, L"WIDEICON", "WIDEICON");
    named("exe_icon", LoadIconW, LoadIconA, self, L"wideicon", "wideicon");
    named("exe_icon", LoadIconW, LoadIconA, self, L"NOSUCHICON", "NOSUCHICON");
    number("exe_icon", LoadIconW, LoadIconA, self, 102);
    number("exe_cursor", LoadCursorW, LoadCursorA, self, 101);
    named("exe_cursor", LoadCursorW, LoadCursorA, self, L"WIDEICON", "WIDEICON");
    for (i = 0; i < sizeof(ICONS) / sizeof(ICONS[0]); i++) {
        number("icon", LoadIconW, LoadIconA, NULL, ICONS[i]);
    }
    for (i = 0; i < sizeof(CURSORS) / sizeof(CURSORS[0]); i++) {
        number("cursor", LoadCursorW, LoadCursorA, NULL, CURSORS[i]);
    }
    put("loadiconw: end\r\n");
    ExitProcess(42);
}
