/*
 * UpdateLayeredWindow の答え、ウィンドウの長方形、届くメッセージ、画素ごとの当たり。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;

typedef struct {
    BYTE op;
    BYTE flags;
    BYTE alpha;
    BYTE format;
} BLEND;

typedef struct {
    DWORD size;
    long width;
    long height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD rest[5];
} HEADER;

typedef struct {
    long cx;
    long cy;
} EXTENT;

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int how);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI SetLayeredWindowAttributes(HWND hwnd, DWORD key, BYTE alpha, DWORD flags);
IMPORT BOOL WINAPI GetLayeredWindowAttributes(HWND hwnd, DWORD *key, BYTE *alpha, DWORD *flags);
IMPORT BOOL WINAPI UpdateLayeredWindow(HWND hwnd, void *screen, const POINT *to, const EXTENT *size, void *source, const POINT *from, DWORD key, const BLEND *blend, DWORD flags);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int width, int height, BOOL repaint);
IMPORT void *WINAPI CreateCompatibleDC(void *dc);
IMPORT void *WINAPI CreateDIBSection(void *dc, const void *info, DWORD usage, void **bits, void *section, DWORD offset);
IMPORT void *WINAPI SelectObject(void *dc, void *object);
#ifndef _WIN64
IMPORT HWND WINAPI WindowFromPoint(POINT point);
#endif

#define MARK 1234

static HWND over;
static void *source;
static int watching;

static LRESULT WINAPI proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    if (watching && hwnd == over) {
        line("  message", message);
    }
    return DefWindowProcA(hwnd, message, wparam, lparam);
}

#ifndef _WIN64
static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
    }
}
#endif

static void place(HWND hwnd) {
    RECT rect = {0, 0, 0, 0};
    GetWindowRect(hwnd, &rect);
    line("  left", (DWORD)rect.left);
    line("  top", (DWORD)rect.top);
    line("  right", (DWORD)rect.right);
    line("  bottom", (DWORD)rect.bottom);
}

static void attributes(HWND hwnd) {
    DWORD key = 0xCCCCCCCCu, flags = 0xCCCCCCCCu, result, error;
    BYTE alpha = 0xCC;
    SetLastError(MARK);
    result = (DWORD)GetLayeredWindowAttributes(hwnd, &key, &alpha, &flags);
    error = GetLastError();
    line("  get", result);
    line("  error", error);
    line("  key", key);
    line("  alpha", alpha);
    line("  flags", flags);
}

static void answer(const char *name, BOOL result) {
    DWORD error = GetLastError();
    line(name, (DWORD)result);
    line(" error", error);
}

/* 指定を一つ変えて呼ぶ。 */
static void ask(const char *name, HWND hwnd, const POINT *to, const EXTENT *size, void *from_dc, const POINT *from, DWORD key, const BLEND *blend, DWORD flags) {
    SetLastError(MARK);
    answer(name, UpdateLayeredWindow(hwnd, NULL, to, size, from_dc, from, key, blend, flags));
}

/* 点 (x, y) で当たるのは over (1) か他 (0) か。 */
static void hits(void) {
#ifndef _WIN64
    static const int columns[6] = {105, 115, 125, 135, 145, 155};
    int i;
    pump();
    for (i = 0; i < 6; i++) {
        POINT point = {0, 0};
        point.x = columns[i];
        point.y = 110;
        line("  hit", WindowFromPoint(point) == over ? 1u : 0u);
    }
#endif
}

/* 40×30。左から 10 画素ずつ: 全く透ける、不透明度 1、抜く色にする緑 (アルファ 0)、不透明。 */
static void *picture(void) {
    static const DWORD columns[4] = {0x00000000u, 0x01010101u, 0x0000FF00u, 0xFF0000FFu};
    HEADER info = {40, 40, -30, 1, 32, 0, {0, 0, 0, 0, 0}};
    DWORD *bits = NULL;
    void *dc = CreateCompatibleDC(NULL);
    int x, y;
    SelectObject(dc, CreateDIBSection(dc, &info, 0, (void **)&bits, NULL, 0));
    for (y = 0; y < 30; y++) {
        for (x = 0; x < 40; x++) {
            bits[y * 40 + x] = columns[x / 10];
        }
    }
    return dc;
}

static HWND made(DWORD ex, DWORD style, HWND parent, int x, int y) {
    return CreateWindowExA(ex, "ulw", "u", style, x, y, 40, 30, parent, NULL, GetModuleHandleA(NULL), NULL);
}

void entry(void) {
    WNDCLASSA wc = {0};
    HWND plain, child, constant;
    POINT to = {100, 100}, from = {0, 0}, shifted = {10, 0}, moved = {100, 200};
    EXTENT size = {40, 30}, narrow = {30, 30}, small = {20, 15}, none = {0, 0}, negative = {-1, 30}, wide = {60, 30};
    BLEND faint = {0, 0, 1, 1}, under = {0, 0, 127, 1}, half = {0, 0, 128, 1}, per = {0, 0, 255, 1}, flat = {0, 0, 128, 0}, zero = {0, 0, 0, 1}, odd = {1, 0, 255, 1}, format = {0, 0, 255, 2}, flagged = {0, 1, 255, 1};
    GetSystemMetrics(0);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ulw: start\r\n");
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "ulw";
    RegisterClassA(&wc);
    source = picture();
    plain = made(0x00000008u, 0x80000000u, NULL, 300, 10);
    over = made(0x00080008u, 0x80000000u, NULL, 100, 100);
    child = made(0, 0x50000000u, plain, 0, 0);
    ask("plain", plain, &to, &size, source, &from, 0, &per, 2);
    ask("child", child, &to, &size, source, &from, 0, &per, 2);
    ask("null", NULL, &to, &size, source, &from, 0, &per, 2);
    ask("stray", (HWND)0x1234, &to, &size, source, &from, 0, &per, 2);
    ask("desktop", GetDesktopWindow(), &to, &size, source, &from, 0, &per, 2);
    ShowWindow(over, 5);
    put("never.updated\r\n");
    hits();
    ask("nothing", over, NULL, NULL, NULL, NULL, 0, NULL, 0);
    ask("blend.only", over, NULL, NULL, NULL, NULL, 0, &flat, 2);
    put("empty.shown\r\n");
    hits();
    ask("no.size", over, &to, NULL, source, &from, 0, &per, 2);
    hits();
    ask("no.from", over, &to, &size, source, NULL, 0, &per, 2);
    ask("size.only", over, NULL, &size, NULL, NULL, 0, &per, 2);
    ask("from.only", over, NULL, NULL, NULL, &from, 0, &per, 2);
    hits();
    ask("zero.size", over, &to, &none, source, &from, 0, &per, 2);
    ask("negative", over, &to, &negative, source, &from, 0, &per, 2);
    ask("wider", over, &to, &wide, source, &from, 0, &per, 2);
    hits();
    ask("flags.zero", over, &to, &size, source, &from, 0, &per, 0);
    hits();
    ask("flags.eight", over, &to, &size, source, &from, 0, &per, 8);
    ask("flags.high", over, &to, &size, source, &from, 0, &per, 0x12);
    ask("opaque.alpha", over, &to, &size, source, &from, 0, &per, 6);
    hits();
    ask("key.alpha", over, &to, &size, source, &from, 0x0000FF00u, &per, 3);
    hits();
    ask("no.blend", over, &to, &size, source, &from, 0, NULL, 2);
    ask("bad.op", over, &to, &size, source, &from, 0, &odd, 2);
    hits();
    ask("bad.format", over, &to, &size, source, &from, 0, &format, 2);
    hits();
    ask("bad.flags", over, &to, &size, source, &from, 0, &flagged, 2);
    hits();
    ask("stock.dc", over, &to, &size, CreateCompatibleDC(NULL), &from, 0, &per, 2);
    ask("per", over, &to, &size, source, &from, 0, &per, 2);
    place(over);
    attributes(over);
    put("per.shown\r\n");
    hits();
    ask("shifted", over, &to, &narrow, source, &shifted, 0, &per, 2);
    hits();
    ask("unshifted", over, &to, &narrow, source, NULL, 0, &per, 2);
    hits();
    ask("faint", over, &to, &size, source, &from, 0, &faint, 2);
    hits();
    ask("back", over, &to, &size, source, &from, 0, &per, 2);
    MoveWindow(over, 100, 100, 60, 30, 0);
    put("larger\r\n");
    place(over);
    hits();
    put("watch\r\n");
    MoveWindow(over, 100, 100, 40, 30, 0);
    ask("under", over, &to, &size, source, &from, 0, &under, 2);
    hits();
    ask("half", over, &to, &size, source, &from, 0, &half, 2);
    hits();
    /* 不透明な絵を置いてから、指定の欠けた呼び方が何を残すかを読む。 */
    ask("solid", over, &to, &size, source, &from, 0, NULL, 4);
    ask("then.no.from", over, &to, &size, source, NULL, 0, &per, 2);
    hits();
    ask("then.size.only", over, NULL, &small, NULL, NULL, 0, NULL, 0);
    place(over);
    hits();
    ask("then.from.only", over, NULL, NULL, NULL, &shifted, 0, &per, 2);
    hits();
    ask("then.wider", over, &to, &wide, source, &from, 0, &per, 2);
    place(over);
    hits();
    ask("then.stock", over, &to, &size, CreateCompatibleDC(NULL), &from, 0, &per, 2);
    place(over);
    hits();
    ask("then.no.size", over, &to, NULL, source, &from, 0, &per, 2);
    place(over);
    hits();
    ask("restored", over, &to, &size, source, &from, 0, &per, 2);
    hits();
    watching = 1;
    ask("move", over, &moved, NULL, NULL, NULL, 0, NULL, 0);
    place(over);
    ask("shrink", over, NULL, &small, source, &from, 0, &per, 2);
    place(over);
    ask("again", over, &to, &size, source, &from, 0, &per, 2);
    place(over);
    watching = 0;
    ask("zero.alpha", over, NULL, NULL, NULL, NULL, 0, &zero, 2);
    hits();
    ask("flat", over, &to, &size, source, &from, 0, &flat, 2);
    hits();
    ask("keyed", over, &to, &size, source, &from, 0x0000FF00u, NULL, 1);
    hits();
    ask("opaque", over, &to, &size, source, &from, 0, NULL, 4);
    hits();
    ask("keyed.per", over, &to, &size, source, &from, 0x000000FFu, &per, 3);
    hits();
    SetLastError(MARK);
    answer("set.after", SetLayeredWindowAttributes(over, 0, 200, 2));
    attributes(over);
    hits();
    ask("after.set", over, &to, &size, source, &from, 0, &per, 2);
    ask("after.set.move", over, &moved, NULL, NULL, NULL, 0, NULL, 0);
    place(over);
    constant = made(0x00080000u, 0x80000000u, NULL, 300, 100);
    SetLayeredWindowAttributes(constant, 0, 200, 2);
    ask("constant", constant, &to, &size, source, &from, 0, &per, 2);
    attributes(constant);
    put("ulw: end\r\n");
    ExitProcess(42);
}
