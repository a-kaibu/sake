/*
 * 隠れた親の下の、見える様式の子ウィンドウへの SetScrollInfo (user32)。Notepad++ の編集欄は、主ウィンドウを見せる前に、
 * 子の編集欄の範囲とページだけ (SIF_RANGE|SIF_PAGE) を置いて、動かせないバーを消す。
 *
 * 呼ぶたびに、手続きの受けたメッセージ、戻り値、最後のエラー、様式、クライアントの大きさ、GetScrollInfo の答えを書く。
 */
#include "out.h"
#include "user.h"
#include "scrollinfo.h"

IMPORT int WINAPI SetScrollInfo(HWND hwnd, int bar, const SCROLLINFO *info, BOOL redraw);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

#define MARK 1234u
#define WS_CHILD 0x40000000u
#define WS_VISIBLE 0x10000000u
#define WS_HSCROLL 0x00100000u
#define WS_VSCROLL 0x00200000u

static HWND watched;
static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        put(hwnd == watched ? "  child" : "  other");
        put_value(" msg", msg);
        if (msg == 0x7Cu || msg == 0x7Du) {
            const DWORD *styles = (const DWORD *)lparam;
            put_value(" which", (DWORD)wparam);
            put_value(" old", styles[0]);
            put_value(" new", styles[1]);
        } else if (msg == 0x83u) {
            const RECT *rect = (const RECT *)lparam;
            put_value(" w", (DWORD)wparam);
            put_value(" left", (DWORD)rect->left);
            put_value(" top", (DWORD)rect->top);
            put_value(" right", (DWORD)rect->right);
            put_value(" bottom", (DWORD)rect->bottom);
        } else if (msg == 0x05u || msg == 0x03u) {
            put_value(" w", (DWORD)wparam);
            put_value(" l", (DWORD)lparam);
        }
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void shown(int bar) {
    SCROLLINFO info;
    DWORD got;
    info.size = sizeof info;
    info.mask = 0x17u;
    info.min = info.max = info.pos = info.track = -1;
    info.page = 0xFFFFFFFFu;
    got = (DWORD)GetScrollInfo(watched, bar, &info);
    put_value("  got", got);
    put_value(" min", (DWORD)info.min);
    put_value(" max", (DWORD)info.max);
    put_value(" page", info.page);
    put_value(" pos", (DWORD)info.pos);
    put("\r\n");
}

static void set(const char *name, int bar, UINT mask, int min, int max, UINT page, int pos, BOOL redraw) {
    SCROLLINFO info;
    RECT rect = {0, 0, 0, 0};
    DWORD got;
    DWORD error;
    info.size = sizeof info;
    info.mask = mask;
    info.min = min;
    info.max = max;
    info.page = page;
    info.pos = pos;
    info.track = 0;
    put(name);
    put("\r\n");
    logging = 1;
    SetLastError(MARK);
    got = (DWORD)SetScrollInfo(watched, bar, &info, redraw);
    error = GetLastError();
    logging = 0;
    put_value("  set", got);
    put_value(" error", error);
    put_value(" style", (DWORD)GetWindowLongA(watched, -16));
    GetClientRect(watched, &rect);
    put_value(" width", (DWORD)rect.right);
    put_value(" height", (DWORD)rect.bottom);
    put("\r\n");
    shown(0);
    shown(1);
}

static HWND made(HINSTANCE module, HWND parent) {
    HWND child = CreateWindowExA(0, "SakeScrollFrame", "", WS_CHILD | WS_HSCROLL | WS_VSCROLL, 0, 0, 200, 150, parent, NULL,
                                 module, NULL);
    ShowWindow(child, 5);
    return child;
}

/* 新しい子で、縦、横の順に一つずつ置き、どの形で覚えを捨てるかを見る。続けて縦を置き直して、捨てた後の形を見る。 */
static void pair(HINSTANCE module, HWND parent, const char *name, UINT mask, int vmin, int vmax, UINT vpage, int hmin,
                 int hmax, UINT hpage) {
    put(name);
    put("\r\n");
    watched = made(module, parent);
    set(" vertical", 1, mask, vmin, vmax, vpage, vmin, TRUE);
    set(" horizontal", 0, mask, hmin, hmax, hpage, hmin, TRUE);
    set(" vertical again", 1, 3u, 0, 50, 5, 0, TRUE);
}

/* 最大が最小より小さい範囲と、長さが 31 ビットに収まらない範囲。前に置いた範囲があるバーと無いバーで、何が残るかを見る。 */
static void reversed(HINSTANCE module, HWND parent) {
    put("reversed\r\n");
    watched = made(module, parent);
    set("reversed new", 1, 3u, 0, -1, 0, 0, TRUE);
    set("reversed new again", 1, 3u, 0, -1, 0, 0, TRUE);
    set("movable", 1, 0x17u, 0, 100, 10, 40, TRUE);
    set("reversed over movable", 1, 3u, 0, -1, 0, 0, TRUE);
    set("movable", 1, 0x17u, 0, 100, 10, 40, TRUE);
    set("reversed far", 1, 0x17u, 5, 2, 3, 4, TRUE);
    set("movable", 1, 0x17u, 0, 100, 10, 40, TRUE);
    set("reversed position only", 1, 4u, 5, 2, 3, 70, TRUE);
    set("reversed range only", 1, 1u, 9, -9, 0, 0, TRUE);
    set("movable", 1, 0x17u, 0, 100, 10, 40, TRUE);
    set("too long", 1, 3u, (int)0x80000000u, 0x7FFFFFFF, 10, 0, TRUE);
    set("movable", 1, 0x17u, 0, 100, 10, 40, TRUE);
    set("longest", 1, 3u, 0, 0x7FFFFFFF, 10, 0, TRUE);
}

void entry(void) {
    HINSTANCE module = (HINSTANCE)GetModuleHandleA(NULL);
    WNDCLASSA class_ = {0};
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    class_.proc = proc;
    class_.instance = module;
    class_.class_name = "SakeScrollFrame";
    RegisterClassA(&class_);
    parent = CreateWindowExA(0, "SakeScrollFrame", "", 0x06CF0000u, 100, 100, 400, 300, NULL, NULL, module, NULL);
    watched = made(module, parent);
    set("vertical unmovable", 1, 3u, 0, 3, 4, 0, TRUE);
    set("horizontal unmovable", 0, 3u, 0, 3, 4, 0, TRUE);
    set("vertical movable", 1, 3u, 0, 50, 5, 0, TRUE);
    set("horizontal movable", 0, 3u, 0, 2000, 180, 0, TRUE);
    set("vertical page", 1, 2u, 7, 7, 9, 7, TRUE);
    set("vertical position", 1, 4u, 7, 7, 7, 30, TRUE);
    set("vertical range", 1, 1u, 0, 20, 7, 7, TRUE);
    set("vertical all quiet", 1, 0x17u, 0, 100, 10, 5, FALSE);
    set("vertical all same", 1, 0x17u, 0, 100, 10, 5, TRUE);
    set("vertical gone quiet", 1, 0x17u, 0, 0, 0, 0, FALSE);
    set("horizontal gone", 0, 0x17u, 0, 0, 0, 0, TRUE);
    pair(module, parent, "zero zero", 3u, 0, 0, 0, 0, 0, 0);
    pair(module, parent, "unmovable zero", 3u, 0, 3, 4, 0, 0, 0);
    pair(module, parent, "zero unmovable", 3u, 0, 0, 0, 0, 3, 4);
    pair(module, parent, "zero paged", 3u, 0, 0, 5, 0, 0, 5);
    pair(module, parent, "flat", 3u, 5, 5, 0, 5, 5, 0);
    pair(module, parent, "all fields", 0x17u, 0, 1, 2, 0, 1, 2);
    pair(module, parent, "range only", 1u, 0, 0, 0, 0, 0, 0);
    reversed(module, parent);
    ExitProcess(42);
}
