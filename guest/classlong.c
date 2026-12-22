/*
 * クラスの欄の 32 ビットの値 (user32 の GetClassLongA・GetClassLongW・SetClassLongA・SetClassLongW) と 16 ビットの語 (GetClassWord・SetClassWord)。
 *
 * - read: 決めた番号と余分のバイトの位置を A と W で読んだ値と最後のエラー。ハンドルと番地は RegisterClassA へ渡したものの名前で書く。
 * - write: 番号ごとに A と W で書いた前の値と最後のエラーと、書いた後に読んだ値。
 * - missing・desktop: 無いウィンドウ、GetDesktopWindow のウィンドウ。
 */
#include "wintree.h"

IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT DWORD WINAPI GetClassLongW(HWND hwnd, int index);
IMPORT DWORD WINAPI SetClassLongA(HWND hwnd, int index, LONG value);
IMPORT DWORD WINAPI SetClassLongW(HWND hwnd, int index, LONG value);
IMPORT unsigned short WINAPI GetClassWord(HWND hwnd, int index);
IMPORT unsigned short WINAPI SetClassWord(HWND hwnd, int index, unsigned short value);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HANDLE WINAPI LoadIconA(HINSTANCE instance, const char *name);
IMPORT HANDLE WINAPI LoadCursorA(HINSTANCE instance, const char *name);

static const char menu_name[] = "SakeMenuOne";
static HANDLE icon;
static HANDLE cursor;
static ATOM atom;

static LRESULT WINAPI other_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void value(DWORD got) {
    if (got == (DWORD)tree_proc) {
        put("tree_proc");
    } else if (got == (DWORD)other_proc) {
        put("other_proc");
    } else if (got == (DWORD)GetModuleHandleA(NULL)) {
        put("module");
    } else if (got != 0 && got == (DWORD)icon) {
        put("icon");
    } else if (got != 0 && got == (DWORD)cursor) {
        put("cursor");
    } else if (got == (DWORD)menu_name) {
        put("menu_name");
    } else if (got == atom) {
        put("atom");
    } else if (got >= 0xFFFF0000u) {
        put("thunk");
    } else if (got >= 0x00010000u) {
        put("pointer");
    } else {
        put_hex(got);
    }
}

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(" ");
    put(name);
    put("=");
    value(got);
    put(" error=");
    put_hex(error);
    SetLastError(MARK);
}

static void read(HWND hwnd, int index) {
    SetLastError(MARK);
    answer("ansi", GetClassLongA(hwnd, index));
    answer("wide", GetClassLongW(hwnd, index));
    answer("word", GetClassWord(hwnd, index));
}

static const int indices[] = {-8, -10, -12, -14, -16, -18, -20, -24, -26, -32, -34, -1, -2, -9, -36, -100, 0, 1, 4, 5, 6, 7, 8, 100};

static void reads(const char *name, HWND hwnd) {
    int i;
    for (i = 0; i < (int)(sizeof indices / sizeof indices[0]); i++) {
        put(name);
        put(" ");
        put_hex((DWORD)indices[i]);
        read(hwnd, indices[i]);
        put("\r\n");
    }
}

static void write(HWND hwnd, int index, DWORD first, DWORD second) {
    put("write ");
    put_hex((DWORD)index);
    SetLastError(MARK);
    answer("ansi", SetClassLongA(hwnd, index, (LONG)first));
    answer("then", GetClassLongA(hwnd, index));
    answer("wide", SetClassLongW(hwnd, index, (LONG)second));
    answer("then", GetClassLongA(hwnd, index));
    answer("word", SetClassWord(hwnd, index, 0x4321));
    answer("then", GetClassLongA(hwnd, index));
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HWND hwnd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    icon = LoadIconA(NULL, (const char *)32512);
    cursor = LoadCursorA(NULL, (const char *)32512);
    wc.style = 3;
    wc.proc = tree_proc;
    wc.class_extra = 8;
    wc.window_extra = 12;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = icon;
    wc.cursor = cursor;
    wc.background = (HANDLE)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeLongClass";
    atom = RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, "SakeLongClass", "", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    put("classlong: start\r\n");
    reads("read", hwnd);
    write(hwnd, -8, (DWORD)menu_name, 0x65);
    write(hwnd, -10, 5, 0);
    write(hwnd, -12, 0, (DWORD)cursor);
    write(hwnd, -14, 0, (DWORD)icon);
    write(hwnd, -16, 0x1000, (DWORD)wc.instance);
    write(hwnd, -18, 16, 20);
    write(hwnd, -20, 16, 20);
    write(hwnd, -24, (DWORD)other_proc, (DWORD)tree_proc);
    write(hwnd, -26, 0, 0x2008);
    write(hwnd, -32, 0x1111, 0x2222);
    write(hwnd, -34, (DWORD)icon, 0);
    write(hwnd, -1, 1, 2);
    write(hwnd, 0, 0x11111111, 0x22222222);
    write(hwnd, 3, 0x33333333, 0x44444444);
    write(hwnd, 4, 0x55555555, 0x66666666);
    write(hwnd, 5, 1, 2);
    write(hwnd, 6, 1, 2);
    write(hwnd, 7, 1, 2);
    reads("after", hwnd);
    reads("missing", tree[GONE]);
    reads("desktop", GetDesktopWindow());
    put("classlong: end\r\n");
    ExitProcess(42);
}
