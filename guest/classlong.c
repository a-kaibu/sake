/*
 * クラスの欄の 32 ビットの値 (user32 の GetClassLongA・GetClassLongW・SetClassLongA・SetClassLongW) と 16 ビットの語
 * (GetClassWord・SetClassWord)。
 *
 * - ansi・wide: RegisterClassA と RegisterClassExW のクラスの、番号と余分のバイトの位置ごとの読み書きの前の値と最後のエラー。
 *   ハンドルと番地は、クラスへ渡したものの名前で書く。手続きは、クラスと同じ文字種の関数だけで問う。
 * - small: 小さいアイコンを渡したクラスの、大きいアイコンと小さいアイコンの読み書き。
 * - later: 替えた後に作るウィンドウの手続き・追加のバイトと、GetClassInfoA の欄。
 * - again: 余分のバイトを書いたクラスを消して、同じ名前で登録し直した後の余分のバイト。
 * - moved: モジュールを替えたクラスの、前のモジュールと新しいモジュールでの GetClassInfoA。
 * - limit: 余分のバイト数ごとの登録の答え。infow: GetClassInfoExW の余分のバイト数。
 * - scan: 名前の無い番号の読み書き (小さいアイコンと手続きと、Windows の内部の値の -2・-6・-27・-29 を除く -40 から -1)。
 * - icons: 大きいアイコンだけを渡したクラスの、アイコンの書き込みの重なり。
 * - missing・desktop: 無いウィンドウと GetDesktopWindow のウィンドウの読み書き (デスクトップは今の値だけを書く)。
 */
#include "wintree.h"
#include "userw.h"

typedef struct {
    UINT size;
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    const char *menu_name;
    const char *class_name;
    HANDLE small;
} WNDCLASSEXA;

IMPORT ATOM WINAPI RegisterClassExA(const WNDCLASSEXA *wc);
IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT DWORD WINAPI GetClassLongW(HWND hwnd, int index);
IMPORT DWORD WINAPI SetClassLongA(HWND hwnd, int index, LONG value);
IMPORT DWORD WINAPI SetClassLongW(HWND hwnd, int index, LONG value);
IMPORT unsigned short WINAPI GetClassWord(HWND hwnd, int index);
IMPORT unsigned short WINAPI SetClassWord(HWND hwnd, int index, unsigned short value);
IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *wc);
IMPORT BOOL WINAPI GetClassInfoExW(HINSTANCE instance, LPCWSTR name, WNDCLASSEXW *wc);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HANDLE WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);

static HANDLE icon;
static HANDLE cursor;
static ATOM atom;

static LRESULT WINAPI other_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT WINAPI wide_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static LRESULT WINAPI wide_other(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static void value(DWORD got) {
    if (got == (DWORD)tree_proc) {
        put("tree_proc");
    } else if (got == (DWORD)other_proc) {
        put("other_proc");
    } else if (got == (DWORD)wide_proc) {
        put("wide_proc");
    } else if (got == (DWORD)wide_other) {
        put("wide_other");
    } else if (got == (DWORD)GetModuleHandleA(NULL)) {
        put("module");
    } else if (got != 0 && got == (DWORD)icon) {
        put("icon");
    } else if (got != 0 && got == (DWORD)cursor) {
        put("cursor");
    } else if (got == atom) {
        put("atom");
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

static void begin(const char *name, int index) {
    put(name);
    put(" ");
    put_hex((DWORD)index);
    SetLastError(MARK);
}

/* 読める番号と、無い番号と、余分の 8 バイトの内と外の位置。 */
static const int indices[] = {-8, -10, -12, -14, -16, -18, -20, -26, -32, -1, -9, -36, -100, 0, 1, 4, 5, 6, 7, 8, 100};
#define INDICES ((int)(sizeof indices / sizeof indices[0]))

static void read(const char *name, HWND hwnd, int index) {
    begin(name, index);
    answer("ansi", GetClassLongA(hwnd, index));
    answer("wide", GetClassLongW(hwnd, index));
    answer("word", GetClassWord(hwnd, index));
    put("\r\n");
}

static void write(const char *name, HWND hwnd, int index, DWORD first, DWORD second) {
    begin(name, index);
    answer("ansi", SetClassLongA(hwnd, index, (LONG)first));
    answer("then", GetClassLongA(hwnd, index));
    answer("wide", SetClassLongW(hwnd, index, (LONG)second));
    answer("then", GetClassLongW(hwnd, index));
    answer("word", SetClassWord(hwnd, index, 0x4321));
    answer("then", GetClassLongA(hwnd, index));
    put("\r\n");
}

static void every(const char *name, HWND hwnd) {
    HINSTANCE module = GetModuleHandleA(NULL);
    int i;
    put(name);
    put("\r\n");
    for (i = 0; i < INDICES; i++) {
        read("read", hwnd, indices[i]);
    }
    write("write", hwnd, -8, 0x64, 0x65);
    write("write", hwnd, -8, 0, 0);
    write("write", hwnd, -10, 5, 0);
    write("write", hwnd, -12, 0, (DWORD)cursor);
    write("write", hwnd, -14, 0, 0);
    write("write", hwnd, -16, 0x1000, (DWORD)module);
    write("write", hwnd, -18, 16, 20);
    write("write", hwnd, -20, 16, 20);
    write("write", hwnd, -26, 0, 0x2008);
    write("write", hwnd, -26, 0x1800, 0x380B);
    write("write", hwnd, -32, 0x1111, 0x2222);
    write("write", hwnd, -1, 1, 2);
    write("write", hwnd, -9, 1, 2);
    write("write", hwnd, -36, 1, 2);
    write("write", hwnd, 0, 0x11111111, 0x22222222);
    write("write", hwnd, 3, 0x33333333, 0x44444444);
    write("write", hwnd, 4, 0x55555555, 0x66666666);
    write("write", hwnd, 5, 1, 2);
    write("write", hwnd, 6, 1, 2);
    write("write", hwnd, 7, 1, 2);
    for (i = 0; i < INDICES; i++) {
        read("after", hwnd, indices[i]);
    }
}

static HWND window(const char *name) {
    return CreateWindowExA(0, name, "", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static ATOM plain(const char *name) {
    WNDCLASSA wc;
    wc.style = 3;
    wc.proc = tree_proc;
    wc.class_extra = 8;
    wc.window_extra = 12;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = icon;
    wc.cursor = cursor;
    wc.background = (HANDLE)6;
    wc.menu_name = NULL;
    wc.class_name = name;
    return RegisterClassA(&wc);
}

static void info(const char *name) {
    WNDCLASSA wc;
    ATOM got = GetClassInfoA(GetModuleHandleA(NULL), name, &wc);
    put("info");
    answer("found", (DWORD)(got != 0));
    answer("style", wc.style);
    answer("proc", (DWORD)wc.proc);
    answer("class_extra", (DWORD)wc.class_extra);
    answer("window_extra", (DWORD)wc.window_extra);
    answer("instance", (DWORD)wc.instance);
    answer("cursor", (DWORD)wc.cursor);
    answer("background", (DWORD)wc.background);
    put("\r\n");
}

static void moved(void) {
    WNDCLASSA wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND hwnd;
    plain("SakeLongMoved");
    hwnd = window("SakeLongMoved");
    SetClassLongA(hwnd, -16, 0x1000);
    begin("moved", -16);
    answer("old", (DWORD)(GetClassInfoA(module, "SakeLongMoved", &wc) != 0));
    answer("new", (DWORD)(GetClassInfoA((HINSTANCE)0x1000, "SakeLongMoved", &wc) != 0));
    SetClassLongA(hwnd, -16, (LONG)module);
    answer("back", (DWORD)(GetClassInfoA(module, "SakeLongMoved", &wc) != 0));
    put("\r\n");
    DestroyWindow(hwnd);
}

static void limit(int bytes) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = tree_proc;
    wc.class_extra = bytes;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeLongLimit";
    begin("limit", bytes);
    answer("registered", (DWORD)(RegisterClassA(&wc) != 0));
    answer("dropped", (DWORD)UnregisterClassA("SakeLongLimit", wc.instance));
    put("\r\n");
}

static void info_wide(void) {
    WNDCLASSEXW wc;
    HINSTANCE module = GetModuleHandleA(NULL);
    wc.size = sizeof wc;
    wc.style = 0;
    wc.proc = wide_proc;
    wc.class_extra = 12;
    wc.window_extra = 4;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = L"SakeLongInfoWide";
    wc.icon_small = NULL;
    RegisterClassExW(&wc);
    wc.class_extra = 0x55;
    wc.window_extra = 0x55;
    begin("infow", 0);
    answer("found", (DWORD)(GetClassInfoExW(module, L"SakeLongInfoWide", &wc) != 0));
    answer("class_extra", (DWORD)wc.class_extra);
    answer("window_extra", (DWORD)wc.window_extra);
    put("\r\n");
}

static void scan(HWND hwnd) {
    int index;
    for (index = -40; index < 0; index++) {
        DWORD got;
        if (index == -34 || index == -29 || index == -27 || index == -24 || index == -6 || index == -2) {
            continue;
        }
        begin("scan", index);
        got = GetClassLongA(hwnd, index);
        answer("read", got);
        if (got == atom && index != -32) {
            answer("write", SetClassLongA(hwnd, index, 1));
            answer("then", GetClassLongA(hwnd, index));
        }
        put("\r\n");
    }
}

/* 大きいアイコンから小さいアイコンを作るクラスの、同じ値と NULL を重ねて書いた答え。 */
static void icons(void) {
    HWND hwnd;
    plain("SakeLongIcons");
    hwnd = window("SakeLongIcons");
    begin("icons", -14);
    answer("same", SetClassLongA(hwnd, -14, (LONG)icon));
    answer("null", SetClassLongA(hwnd, -14, 0));
    answer("null", SetClassLongA(hwnd, -14, 0));
    answer("icon", SetClassLongA(hwnd, -14, (LONG)icon));
    answer("same", SetClassLongA(hwnd, -14, (LONG)icon));
    put("\r\n");
    begin("icons", -34);
    answer("null", SetClassLongA(hwnd, -34, 0));
    answer("icon", SetClassLongA(hwnd, -34, (LONG)icon));
    answer("same", SetClassLongA(hwnd, -34, (LONG)icon));
    answer("big", SetClassLongA(hwnd, -14, (LONG)icon));
    answer("null", SetClassLongA(hwnd, -34, 0));
    answer("null", SetClassLongA(hwnd, -34, 0));
    answer("big", SetClassLongA(hwnd, -14, (LONG)icon));
    put("\r\n");
    DestroyWindow(hwnd);
}

static void wide(void) {
    WNDCLASSEXW wc;
    HWND hwnd;
    wc.size = sizeof wc;
    wc.style = 3;
    wc.proc = wide_proc;
    wc.class_extra = 8;
    wc.window_extra = 12;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = icon;
    wc.cursor = cursor;
    wc.background = (HANDLE)6;
    wc.menu_name = NULL;
    wc.class_name = L"SakeLongWide";
    wc.icon_small = NULL;
    atom = RegisterClassExW(&wc);
    hwnd = CreateWindowExW(0, L"SakeLongWide", L"", WS_POPUP, 0, 0, 10, 10, NULL, NULL, wc.instance, NULL);
    every("wide", hwnd);
    begin("proc", -24);
    answer("get", GetClassLongW(hwnd, -24));
    answer("set", SetClassLongW(hwnd, -24, (LONG)wide_other));
    answer("then", GetClassLongW(hwnd, -24));
    answer("word", GetClassWord(hwnd, -24));
    put("\r\n");
    DestroyWindow(hwnd);
}

static void small(void) {
    WNDCLASSEXA wc;
    HWND hwnd;
    wc.size = sizeof wc;
    wc.style = 0;
    wc.proc = tree_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeLongSmall";
    wc.small = icon;
    atom = RegisterClassExA(&wc);
    hwnd = window("SakeLongSmall");
    put("small\r\n");
    read("read", hwnd, -14);
    read("read", hwnd, -34);
    read("read", hwnd, 0);
    begin("big", -14);
    answer("ansi", SetClassLongA(hwnd, -14, (LONG)icon));
    answer("small", GetClassLongA(hwnd, -34));
    answer("wide", SetClassLongW(hwnd, -14, 0));
    answer("small", GetClassLongA(hwnd, -34));
    put("\r\n");
    write("write", hwnd, -34, (DWORD)icon, 0);
    read("after", hwnd, -14);
    write("write", hwnd, -34, (DWORD)icon, (DWORD)icon);
    DestroyWindow(hwnd);
}

void entry(void) {
    HWND hwnd;
    HWND next;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    plant();
    icon = LoadIconA(NULL, (const char *)32512);
    cursor = LoadCursorA(NULL, (const char *)32512);
    put("classlong: start\r\n");
    atom = plain("SakeLongClass");
    hwnd = window("SakeLongClass");
    begin("proc", -24);
    answer("get", GetClassLongA(hwnd, -24));
    answer("set", SetClassLongA(hwnd, -24, (LONG)other_proc));
    answer("then", GetClassLongA(hwnd, -24));
    answer("window", (DWORD)GetWindowLongA(hwnd, -4));
    answer("word", SetClassWord(hwnd, -24, 1));
    put("\r\n");
    scan(hwnd);
    every("ansi", hwnd);
    next = window("SakeLongClass");
    begin("later", 0);
    answer("proc", (DWORD)GetWindowLongA(next, -4));
    answer("fits", (DWORD)SetWindowLongA(next, 16, 7));
    answer("over", (DWORD)SetWindowLongA(next, 17, 7));
    answer("old", (DWORD)SetWindowLongA(hwnd, 8, 7));
    answer("old.over", (DWORD)SetWindowLongA(hwnd, 9, 7));
    put("\r\n");
    DestroyWindow(next);
    DestroyWindow(hwnd);
    plain("SakeLongInfo");
    hwnd = window("SakeLongInfo");
    info("SakeLongInfo");
    SetClassLongA(hwnd, -26, 0);
    SetClassLongA(hwnd, -24, (LONG)other_proc);
    SetClassLongA(hwnd, -18, 4);
    SetClassLongA(hwnd, -12, 0);
    SetClassLongA(hwnd, -10, 3);
    info("SakeLongInfo");
    SetClassLongA(hwnd, 0, 0x12345678);
    DestroyWindow(hwnd);
    UnregisterClassA("SakeLongInfo", GetModuleHandleA(NULL));
    atom = plain("SakeLongInfo");
    hwnd = window("SakeLongInfo");
    read("again", hwnd, 0);
    DestroyWindow(hwnd);
    icons();
    moved();
    limit(1);
    limit(40);
    limit(41);
    limit(1024);
    limit(0x10000);
    limit(-1);
    wide();
    info_wide();
    small();
    for (i = 0; i < INDICES; i++) {
        read("missing", tree[GONE], indices[i]);
        write("missing.write", tree[GONE], indices[i], 0, 0);
    }
    for (i = 0; i < INDICES; i++) {
        if (indices[i] != -16) {
            read("desktop", GetDesktopWindow(), indices[i]);
        }
    }
    write("desktop.write", GetDesktopWindow(), -8, 0, 0);
    write("desktop.write", GetDesktopWindow(), -10, 2, 2);
    write("desktop.write", GetDesktopWindow(), -26, 8, 8);
    write("desktop.write", GetDesktopWindow(), -32, 0x8001, 0x8001);
    write("desktop.write", GetDesktopWindow(), -36, 0, 0);
    write("desktop.write", GetDesktopWindow(), 0, 0, 0);
    put("classlong: end\r\n");
    ExitProcess(42);
}
