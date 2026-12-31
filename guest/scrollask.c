/*
 * GetScrollInfo の fMask と大きさごとの答え (user32)。Notepad++ の編集欄は、範囲とページだけ (SIF_RANGE|SIF_PAGE) を尋ねる。
 *
 * 隠れた重なるウィンドウと、その子に、範囲を置く前と後で、縦横の GetScrollInfo を mask と大きさを変えて呼び、答え、最後のエラー、
 * 呼ぶ前に印を入れた欄の全てを書く。
 */
#include "out.h"
#include "user.h"
#include "scrollinfo.h"

IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const SCROLLINFO *info, BOOL redraw);

IMPORT BOOL WINAPI GetScrollRange(HWND hwnd, int bar, int *min, int *max);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);

#define MARK 1234u
#define WS_CHILD 0x40000000u
#define WS_HSCROLL 0x00100000u
#define WS_VSCROLL 0x00200000u

static const UINT masks[] = {0x17u, 3u, 0u, 1u, 2u, 4u, 8u, 0x10u, 5u, 0x13u, 0x1Fu};
static const UINT sizes[] = {28u, 24u};

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void ask(HWND window, int bar, UINT size, UINT mask) {
    struct {
        SCROLLINFO info;
        DWORD after;
    } held;
    DWORD got;
    DWORD error;
    held.info.size = size;
    held.info.mask = mask;
    held.info.min = held.info.max = held.info.pos = held.info.track = -1;
    held.info.page = 0xFFFFFFFFu;
    held.after = 0xAAAAAAAAu;
    SetLastError(MARK);
    got = (DWORD)GetScrollInfo(window, bar, &held.info);
    error = GetLastError();
    put_value("  bar", (DWORD)bar);
    put_value(" size", size);
    put_value(" mask", mask);
    put_value(" got", got);
    put_value(" error", error);
    put_value(" min", (DWORD)held.info.min);
    put_value(" max", (DWORD)held.info.max);
    put_value(" page", held.info.page);
    put_value(" pos", (DWORD)held.info.pos);
    put_value(" track", (DWORD)held.info.track);
    put_value(" after", held.after);
    put("\r\n");
}

static void all(const char *name, HWND window) {
    int bar;
    DWORD i;
    put(name);
    put("\r\n");
    for (bar = 0; bar < 2; bar++) {
        for (i = 0; i < sizeof sizes / sizeof sizes[0] * (sizeof masks / sizeof masks[0]); i++) {
            ask(window, bar, sizes[i / (sizeof masks / sizeof masks[0])], masks[i % (sizeof masks / sizeof masks[0])]);
        }
    }
}

static HWND made(HINSTANCE module, DWORD style, HWND parent) {
    return CreateWindowExA(0, "SakeScrollAsk", "", style, 100, 100, 200, 150, parent, NULL, module, NULL);
}

static void reach(HWND window, int bar) {
    int min = -1;
    int max = -1;
    DWORD got;
    DWORD error;
    DWORD pos;
    SetLastError(MARK);
    got = (DWORD)GetScrollRange(window, bar, &min, &max);
    error = GetLastError();
    put_value("  range", got);
    put_value(" error", error);
    put_value(" min", (DWORD)min);
    put_value(" max", (DWORD)max);
    SetLastError(MARK);
    pos = (DWORD)GetScrollPos(window, bar);
    error = GetLastError();
    put_value(" pos", pos);
    put_value(" error", error);
    put("\r\n");
}

/* 作った直後の、何も置いていないウィンドウの縦横の答え。 */
static void born(const char *name, HWND window) {
    put(name);
    put(window != NULL ? "" : " not created");
    put("\r\n");
    ask(window, 0, 28u, 0x17u);
    ask(window, 1, 28u, 0x17u);
    reach(window, 0);
    reach(window, 1);
}

static void state(const char *name, HWND window) {
    SCROLLINFO info;
    all(name, window);
    info.size = sizeof info;
    info.mask = 0x17u;
    info.min = 2;
    info.max = 90;
    info.page = 11;
    info.pos = 7;
    info.track = 0;
    put_value("set", (DWORD)SetScrollInfo(window, 1, &info, TRUE));
    put("\r\n");
    all("set vertical", window);
}

void entry(void) {
    HINSTANCE module = (HINSTANCE)GetModuleHandleA(NULL);
    WNDCLASSA class_ = {0};
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    class_.proc = proc;
    class_.instance = module;
    class_.class_name = "SakeScrollAsk";
    RegisterClassA(&class_);
    parent = made(module, 0x06CF0000u, NULL);
    state("overlapped", parent);
    born("child both", made(module, WS_CHILD | WS_HSCROLL | WS_VSCROLL, parent));
    born("child vertical", made(module, WS_CHILD | WS_VSCROLL, parent));
    born("child horizontal", made(module, WS_CHILD | WS_HSCROLL, parent));
    born("child none", made(module, WS_CHILD, parent));
    ExitProcess(42);
}
