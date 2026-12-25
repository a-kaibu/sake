/*
 * guest/wizpaint.c と guest/wizja.c の縦断シナリオ。名前 SCENARIO と文字 CANCEL_TEXT・NEXT_TEXT・BODY_TEXT・TITLE_TEXT と、画素を書く説明の行の数 TEXT_ROWS は読む側が決め、
 * WIZARD_PARTS_ONLY があれば、部品だけを読んで、手順は読む側が書く (guest/wiznext.c)。
 * APP_MESSAGES があれば、描き終えたコントロールへアプリの番号 (0x8000 から 0xBFFF) のメッセージも送る。
 *
 * 見えるウィザードの、BUTTON と STATIC を元にしたゲストのクラスのコントロールの描き方の縦断シナリオ。体験版 c02c の Inno Setup の
 * 子 trial.tmp は、前面でない活性のポップアップの下の隠れた持ち主を持つフォームを SW_SHOWNORMAL で見せ、フォームの WM_ACTIVATE の中で
 * 「次へ」のボタンへ SetFocus し、WM_CTLCOLORSTATIC と WM_CTLCOLORBTN には自分の色を置いてブラシを返す。体験版と同じ
 * Common-Controls 6 の manifest (guest/wizpaint.rc) を持つ。
 *
 * 作る・見せる・取り出す間のメッセージと、描き終えた後のコントロールの長方形の画素を書く。画素は行ごとに色と続く数、前の行と同じなら
 * = だけ。親に届く描く DC は、切り取りの箱と選んであるフォントも書く。フォーカスを移した後の最後のエラーは入力文脈 (IME の設定) で
 * 変わるので、移した直後に印へ戻す。
 */
#ifndef SAKE_GUEST_WIZPAINT_H
#define SAKE_GUEST_WIZPAINT_H
/* derived.h に、WM_GETTEXT の入れ物の大きさも書かせる。 */
#define LOG_TEXT_SIZE
#include "winlog.h"
#include "derived.h"

typedef struct {
    DWORD size;
    LONG width;
    LONG height;
    unsigned short planes;
    unsigned short bits;
    DWORD compression;
    DWORD image_size;
    LONG x_per_meter;
    LONG y_per_meter;
    DWORD colors_used;
    DWORD colors_important;
    DWORD colors[1];
} BITMAPINFO1;

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT DWORD WINAPI GetSysColor(int index);
IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI BitBlt(HANDLE to, int x, int y, int cx, int cy, HANDLE from, int from_x, int from_y, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);
IMPORT int WINAPI GetClipBox(HANDLE dc, RECT *box);
IMPORT HANDLE WINAPI GetCurrentObject(HANDLE dc, UINT type);
#ifdef PROBE
IMPORT HWND WINAPI WindowFromDC(HANDLE dc);
IMPORT DWORD WINAPI GetObjectType(HANDLE object);
IMPORT BOOL WINAPI GetViewportOrgEx(HANDLE dc, POINT *point);
#endif
IMPORT HBRUSH WINAPI CreateSolidBrush(DWORD color);
IMPORT DWORD WINAPI SetTextColor(HANDLE dc, DWORD color);
IMPORT DWORD WINAPI SetBkColor(HANDLE dc, DWORD color);
IMPORT void WINAPI Sleep(DWORD ms);
IMPORT HANDLE WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset,
                                 DWORD out_precision, DWORD clip_precision, DWORD quality, DWORD pitch, LPCSTR face);

#define WIDTH 580
#define HEIGHT 332
#define WM_TIMER 0x0113u
#define CTLCOLOREDIT 0x0133u
#define CTLCOLORBTN 0x0135u
#define CTLCOLORSTATIC 0x0138u
#define NM_CUSTOMDRAW 0xFFFFFFF4u

static HWND next;
static HANDLE small;
static HANDLE large;
static HBRUSH page_brush;
static HBRUSH face_brush;

static HANDLE pick_font(int height, int weight) {
    return CreateFontA(height, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 0, 0, "MS PGothic");
}

static void put_count(int value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(&digits[at]);
}

/* ゲストが足す、描く DC の記録。 */
#ifndef EXTRA_DC
#define EXTRA_DC(dc, box) ((void)0)
#endif

/* 描く DC の、切り取りの箱と選んであるフォント。 */
static void put_dc(HANDLE dc) {
    RECT box;
    HANDLE font = GetCurrentObject(dc, 6);
    put_value(" clip", (DWORD)GetClipBox(dc, &box));
    put_rect(" box", &box);
    put(font == small ? " font=small" : font == large ? " font=large" : " font=other");
    EXTRA_DC(dc, &box);
#ifdef PROBE
    {
        POINT at = {0, 0};
        put_window(" from", WindowFromDC(dc));
        put_value(" type", GetObjectType(dc));
        GetViewportOrgEx(dc, &at);
        put_value(" org", (DWORD)at.x);
        put_value(",", (DWORD)at.y);
    }
#endif
}

/* NMCUSTOMDRAW の段・長方形・項目・状態。 */
static void put_custom_draw(const DWORD *draw) {
    indent();
    put_value("draw stage", draw[3]);
    put_rect(" rect", (const RECT *)&draw[5]);
    put_value(" item", draw[9]);
    put_value(" state", draw[10]);
    put_dc((HANDLE)draw[4]);
    put("\r\n");
}

static LRESULT CALLBACK form_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error = GetLastError();
    if (msg == CTLCOLORBTN || msg == CTLCOLORSTATIC || msg == CTLCOLOREDIT) {
        int page = msg != CTLCOLORBTN;
        if (logging) {
            indent();
            put_window("color", hwnd);
            put_value(" msg", msg);
            put_value(" error", error);
            put_window(" window", (HWND)lparam);
            put_dc((HANDLE)wparam);
            put("\r\n");
        }
        SetTextColor((HANDLE)wparam, GetSysColor(8));
        SetBkColor((HANDLE)wparam, GetSysColor(page && page_brush != face_brush ? 5 : 15));
        SetLastError(error);
        return (LRESULT)(page ? page_brush : face_brush);
    }
    if (logging && (msg == WM_ERASEBKGND || msg == WM_PRINTCLIENT)) {
        indent();
        put("on");
        put_dc((HANDLE)wparam);
        put("\r\n");
    }
    if (logging && msg == WM_NOTIFY && ((const DWORD *)lparam)[2] == NM_CUSTOMDRAW) {
        put_custom_draw((const DWORD *)lparam);
    }
    SetLastError(error);
    if (msg == WM_ACTIVATE && (wparam & 0xFFFFu) != 0 && next != NULL) {
        HWND before;
        enter(hwnd, msg, wparam, lparam);
        call_begin("setfocus");
        before = SetFocus(next);
        SetLastError(MARK);
        call_end("setfocus", before != NULL);
        leave(hwnd, msg, lparam, 0);
        return 0;
    }
    return derived_proc(hwnd, msg, wparam, lparam);
}

static inline void derive(const char *base, const char *derived, int first, int last) {
    WNDCLASSA info;
    WNDCLASSA wc;
    int i;
    class_info(base, NULL, base, &info);
    wc = info;
    wc.style = 0xB;
    wc.proc = derived_proc;
    wc.instance = module;
    wc.class_name = derived;
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    for (i = first; i <= last; i++) {
        inherited[i] = info.proc;
    }
}

static void add(const char *name, HBRUSH brush) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = form_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = brush;
    wc.menu_name = NULL;
    wc.class_name = name;
    put_value(name, RegisterClassA(&wc) != 0);
    put("\r\n");
}

static void reveal(HWND hwnd) {
    call_begin("reveal");
    call_end("reveal", (DWORD)SetWindowPos(hwnd, NULL, 0, 0, 0, 0, 0x57u));
}

static inline void state(const char *name) {
    put(name);
    put_window(" active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put("\r\n");
}

/* 書かずに配る。 */
static void dispatch_quietly(const MSG *msg) {
    int saved = logging;
    logging = 0;
    DispatchMessageA(msg);
    logging = saved;
}

/* 取り出して配る。配る前の最後のエラーは印にする。テーマの縁の色の移り変わりのタイマーは、届く数が時刻で変わるので書かない。 */
static void deliver(void) {
    MSG msg;
    int i;
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE); i++) {
        if (msg.message != WM_TIMER && is_watched(msg.hwnd) && !unlogged(msg.message, msg.lparam)) {
            put_window("peek", msg.hwnd);
            put_value(" msg", msg.message);
            put_value(" wparam", msg.wparam);
            put_value(" lparam", (DWORD)msg.lparam);
            put("\r\n");
        }
        SetLastError(MARK);
        if (msg.message == WM_TIMER) {
            dispatch_quietly(&msg);
        } else {
            DispatchMessageA(&msg);
        }
    }
    put_value("delivered_all", i < 40);
    put("\r\n");
}

static void quiet_wait(void) {
    MSG msg;
    int i;
    int saved = logging;
    logging = 0;
    for (i = 0; i < 40; i++) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        Sleep(50);
    }
    logging = saved;
}

/* H と書く色 (0x00RRGGBB)。画素に無い値なら、どの色も H と書かない。 */
static DWORD highlight = 0xFF000000u;

static void picture(const char *name, HWND form, int left, int top, int cx, int cy) {
    static DWORD *bits;
    static HANDLE memory;
    static DWORD last[WIDTH];
    HANDLE dc = GetDC(form);
    int x;
    int y;
    if (memory == NULL) {
        BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
        memory = CreateCompatibleDC(dc);
        SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    }
    BitBlt(memory, 0, 0, WIDTH, HEIGHT, dc, 0, 0, 0x00CC0020u);
    GdiFlush();
    ReleaseDC(form, dc);
    put("picture ");
    put(name);
    put("\r\n");
    for (y = 0; y < cy; y++) {
        const DWORD *row = &bits[(top + y) * WIDTH + left];
        int equal = y != 0;
        for (x = 0; equal && x < cx; x++) {
            equal = (row[x] & 0xFFFFFFu) == last[x];
        }
        if (equal) {
            put("=\r\n");
            continue;
        }
        for (x = 0; x < cx;) {
            DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < cx && (row[x] & 0xFFFFFFu) == color) {
                last[x] = color;
                x++;
                run++;
            }
            put(color == 0xF0F0F0u ? "." : color == 0 ? "#" : color == 0xFFFFFFu ? "W" : color == highlight ? "H" : "?");
            if (color != 0xF0F0F0u && color != 0 && color != 0xFFFFFFu && color != highlight) {
                put_hex(color);
            }
            put_count(run);
            put(" ");
        }
        put("\r\n");
    }
}

#ifndef WIZARD_PARTS_ONLY
static void pictures(HWND form) {
    picture("next", form, 362, 302, 97, 21);
    picture("cancel", form, 471, 302, 97, 21);
    picture("title", form, 205, 15, 351, 49);
    picture("text", form, 205, 64, 351, TEXT_ROWS);
}

#ifdef APP_MESSAGES
static void app_message(HWND hwnd, UINT msg) {
    call_begin("app");
    call_end("app", (DWORD)SendMessageA(hwnd, msg, 1, 2));
}
#endif

void entry(void) {
    HWND app;
    HWND main_form;
    HWND form;
    HWND page;
    HWND cancel;
    HWND title;
    HWND text;
    HWND before;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(SCENARIO ": start\r\n");
    module = GetModuleHandleA(NULL);
    small = pick_font(-12, 400);
    large = pick_font(-16, 700);
    add("SakeForm", (HBRUSH)16);
    add("SakePage", (HBRUSH)6);
    app = CreateWindowExA(0, "SakeForm", "app", 0x94CA0000u, 512, 384, 0, 0, NULL, NULL, module, NULL);
    watch(0, app, "app");
    page_brush = CreateSolidBrush(GetSysColor(5));
    face_brush = CreateSolidBrush(GetSysColor(15));
    quiet_wait();
    main_form = CreateWindowExA(0, "SakeForm", "main", 0x06CF0000u, 1, 95, 320, 240, app, NULL, module, NULL);
    form = CreateWindowExA(0, "SakeForm", "form", 0x06CA0000u, 214, 174, 596, 371, main_form, NULL, module, NULL);
    watch(1, form, "form");
    page = CreateWindowExA(0, "SakePage", "", WS_PAGE, 0, 0, 580, 289, form, NULL, module, NULL);
    watch(2, page, "page");
    logging = 1;
    derive("BUTTON", "SakeButton", 3, 4);
    cancel = window("cancel", 3, "SakeButton", 0, 0x44010000u, CANCEL_TEXT, 471, 302, 97, 21, form);
    SendMessageA(cancel, WM_SETFONT, (WPARAM)small, 1);
    reveal(cancel);
    next = window("next", 4, "SakeButton", 0, 0x44010001u, NEXT_TEXT, 362, 302, 97, 21, form);
    SendMessageA(next, WM_SETFONT, (WPARAM)small, 1);
    reveal(next);
    derive("STATIC", "SakeLabel", 5, 6);
    text = window("text", 5, "SakeLabel", 0, 0x44000180u, BODY_TEXT, 205, 64, 351, 222, page);
    SendMessageA(text, WM_SETFONT, (WPARAM)small, 1);
    reveal(text);
    title = window("title", 6, "SakeLabel", 0, 0x44000180u, TITLE_TEXT, 205, 15, 351, 49, page);
    SendMessageA(title, WM_SETFONT, (WPARAM)large, 1);
    reveal(title);
    reveal(page);
    call_begin("uistate");
    call_end("uistate", (DWORD)SendMessageA(form, 0x0127u, 3, 0));
    call_begin("show");
    call_end("show", (DWORD)ShowWindow(form, 1));
    state("shown");
    deliver();
    state("drained");
    quiet_wait();
    pictures(form);
#ifdef APP_MESSAGES
    /* VCL が元の手続きへ渡す CM_* と CN_* の番号。 */
    app_message(next, 0xB029u);
    app_message(text, 0xB029u);
    app_message(next, 0x8000u);
    app_message(title, 0xBFFFu);
    deliver();
#endif
    call_begin("focus.cancel");
    before = SetFocus(cancel);
    SetLastError(MARK);
    call_end("focus.cancel", before == next);
    deliver();
    quiet_wait();
    picture("next.unfocused", form, 362, 302, 97, 21);
    picture("cancel.focused", form, 471, 302, 97, 21);
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
#endif

#endif
