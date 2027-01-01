/*
 * 画面に出した SysListView32 (レポート表示、7-Zip File Manager の様式と拡張様式 0x10) と見出しの大きさと絵と、親が受けるメッセージを問う
 * ゲスト。列を置いてから見せ、クライアントの画素を行ごとの (色:数) で書く。フォーカスは置かない (前面かで変わる)。
 */
#include "out.h"
/* 埋め込みフォントと画像の帯は toolbarpaint.h のものを使う。 */
#define run __attribute__((unused)) toolbarpaint_run
#include "toolbarpaint.h"
#undef run
#include "paint.h"

#undef WIDTH
#undef HEIGHT
#define WIDTH 240
#define HEIGHT 96

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI InitCommonControlsEx(const void *controls);

#define LVM_FIRST 0x1000u

typedef struct {
    UINT mask;
    int fmt;
    int cx;
    const char *text;
    int text_max;
    int subitem;
} Column;

typedef struct {
    UINT mask;
    int item;
    int subitem;
    UINT state;
    UINT state_mask;
    const char *text;
    int text_max;
    int image;
    LPARAM param;
} Item;

static DWORD *shot;
static HDC canvas;
static int watching;

/* WM_NOTIFY の番号と、NM_CUSTOMDRAW の段と項目と副項目を書く。 */
static void notified(const DWORD *words) {
    if (words[2] == (DWORD)-12) {
        number(" draw.stage=", (int)words[3]);
        number(" item=", (int)words[9]);
        number(" state=", (int)words[10]);
        number(" rc=", (int)words[5]);
        number(",", (int)words[6]);
        number(",", (int)words[7]);
        number(",", (int)words[8]);
        number(" param=", (int)words[11]);
        return;
    }
    number(" code=", (int)words[2]);
    if (words[2] == (DWORD)-160 || words[2] == (DWORD)-161 || words[2] == (DWORD)-150) {
        number(" mask=", (int)words[3]);
        number(" item=", (int)words[4]);
        number(" sub=", (int)words[5]);
        number(" state=", (int)words[6]);
        number(" statemask=", (int)words[7]);
        number(" buffer=", words[8] != 0);
        number(" max=", (int)words[9]);
        number(" image=", (int)words[10]);
        number(" param=", (int)words[11]);
    }
}

__declspec(dllimport) int WINAPI MoveWindow(HWND hwnd, int x, int y, int width, int height, int repaint);

static int unicode;

static int answering;
static char answers[3][3][4];

/* LVN_GETDISPINFOA に、問われた項目と列の文字と像の番号を答える。 */
static void answered(DWORD *words) {
    char *text = answers[words[4] % 3][words[5] % 3];
    text[0] = (char)('a' + words[4]);
    text[1] = (char)('0' + words[5]);
    text[2] = 0;
    if (words[3] & 1u) words[8] = (DWORD)text;
    if (words[3] & 2u) words[10] = words[4] & 1u;
}

static LRESULT WINAPI parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (unicode && msg == 0x0055u) return 2;
    if (watching && (msg == 0x004Eu || msg == 0x0014u || msg == 0x000Fu || msg == 0x0138u)) {
        put("  parent msg=");
        put_hex(msg);
        if (msg == 0x004Eu) {
            notified((const DWORD *)lparam);
        }
        put("\r\n");
    }
    if (answering && msg == 0x004Eu && ((const DWORD *)lparam)[2] == (DWORD)-150) answered((DWORD *)lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void dumped(const char *label, HWND list) {
    RECT all;
    HDC dc;
    HBRUSH back = CreateSolidBrush(0x00FF00FFu);
    int x;
    int y;
    all.left = 0;
    all.top = 0;
    all.right = WIDTH;
    all.bottom = HEIGHT;
    FillRect(canvas, &all, back);
    DeleteObject(back);
    dc = GetDC(list);
    BitBlt(canvas, 0, 0, WIDTH, HEIGHT, dc, 0, 0, 0x00CC0020u);
    ReleaseDC(list, dc);
    GdiFlush();
    put(label);
    put(" pixels:\r\n");
    for (y = 0; y < HEIGHT; y++) {
        x = 0;
        while (x < WIDTH) {
            DWORD color = shot[y * WIDTH + x] & 0x00FFFFFFu;
            int count = 0;
            while (x + count < WIDTH && (shot[y * WIDTH + x + count] & 0x00FFFFFFu) == color) {
                count++;
            }
            put(" ");
            put_hex(color);
            number(":", count);
            x += count;
        }
        put("\r\n");
    }
}

static void say(const char *label, DWORD value) {
    put(label);
    put_hex(value);
    put("\r\n");
}

static void add(HWND list, int index, const char *name, const char *size, int image) {
    Item item = {0};
    item.mask = 0x0007u; /* TEXT | IMAGE | PARAM */
    item.item = index;
    item.text = name;
    item.image = image;
    item.param = index;
    say(" insert=", (DWORD)SendMessageA(list, LVM_FIRST + 7u, 0, (LPARAM)&item));
    item.mask = 0x0001u;
    item.subitem = 1;
    item.text = size;
    SendMessageA(list, LVM_FIRST + 46u, (WPARAM)index, (LPARAM)&item);
}

static void column(HWND list, int index, const char *text, int width, int format) {
    Column column = {0};
    column.mask = 0x0007u;
    column.fmt = format;
    column.cx = width;
    column.text = text;
    say(" column=", (DWORD)SendMessageA(list, LVM_FIRST + 27u, (WPARAM)index, (LPARAM)&column));
}

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);

/* 見出しの窓の長方形 (一覧の窓の左上から)、様式、見えるか。 */
static void header_at(const char *label, HWND list) {
    HWND header = (HWND)SendMessageA(list, LVM_FIRST + 31u, 0, 0);
    RECT outer;
    RECT rect;
    GetWindowRect(list, &outer);
    GetWindowRect(header, &rect);
    put(label);
    number(" left=", rect.left - outer.left);
    number(" top=", rect.top - outer.top);
    number(" right=", rect.right - outer.left);
    number(" bottom=", rect.bottom - outer.top);
    number(" style=", (int)GetWindowLongA(header, -16));
    number(" visible=", IsWindowVisible(header));
    put("\r\n");
}

/* 項目の無い一覧。 */
static void scene(const char *name, HWND parent, DWORD style, HGDIOBJ font) {
    HWND list;
    put("== ");
    put(name);
    put("\r\n");
    list = CreateWindowExA(0, "SysListView32", "", style, 0, 0, WIDTH, HEIGHT, parent, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(list, 0);
    SendMessageA(list, LVM_FIRST + 54u, 0, 0x10);
    /* 字形が同じになるように、埋め込みの白黒のフォントで描かせる。 */
    SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    column(list, 0, "Name", 140, 0);
    column(list, 1, "Size", 80, 1);
    watching = 1;
    put("show\r\n");
    ShowWindow(list, 5);
    header_at("shown", list);
    UpdateWindow(list);
    header_at("painted", list);
    dumped(name, list);
    put("redraw\r\n");
    InvalidateRect(list, NULL, 1);
    UpdateWindow(list);
    watching = 0;
    dumped(name, list);
    DestroyWindow(list);
}

static void placed(HWND list) {
    RECT rect = {0, 0, 0, 0};
    number(" rect=", (int)SendMessageA(list, LVM_FIRST + 14u, 0, (LPARAM)&rect));
    number(" left=", (int)rect.left);
    number(" top=", (int)rect.top);
    number(" right=", (int)rect.right);
    number(" bottom=", (int)rect.bottom);
    number(" top.index=", (int)SendMessageA(list, LVM_FIRST + 39u, 0, 0));
    number(" page=", (int)SendMessageA(list, LVM_FIRST + 40u, 0, 0));
    put("\r\n");
}

/* 隠れた親 (子のウィンドウ) に WS_VISIBLE で作った一覧の見出しの大きさと、親を見せた後の絵。 */
static void sized(const char *name, HWND top, int fonted, int late, HGDIOBJ font) {
    HWND list;
    HWND parent = CreateWindowExA(0, "SakeListShow", "panel", 0x40000000u, 0, 0, WIDTH, HEIGHT, top, NULL, GetModuleHandleA(NULL), NULL);
    put("== ");
    put(name);
    put("\r\n");
    list = CreateWindowExA(0, "SysListView32", "", 0x56010241u, 0, 0, WIDTH, HEIGHT, parent, NULL, GetModuleHandleA(NULL), NULL);
    header_at("created", list);
    if (fonted) SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    column(list, 0, "Name", 140, 0);
    header_at("one column", list);
    column(list, 1, "Size", 80, 1);
    header_at("two columns", list);
    if (late) SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    header_at("font", list);
    add(list, 0, "Docs", "10", 0);
    header_at("item", list);
    MoveWindow(list, 0, 0, 200, HEIGHT, 1);
    header_at("narrowed", list);
    MoveWindow(list, 0, 0, WIDTH, HEIGHT, 1);
    header_at("widened", list);
    placed(list);
    SendMessageA(list, LVM_FIRST + 8u, 0, 0);
    watching = 1;
    ShowWindow(parent, 5);
    header_at("parent shown", list);
    UpdateWindow(parent);
    watching = 0;
    header_at("parent painted", list);
    if (fonted || late) dumped(name, list);
    DestroyWindow(parent);
}

#define SELECTED 1
#define FOCUSED 2
#define LONG 4
#define CALLBACKS 8
#define CARET 16
#define LONE 32
#define LIVE 64
#define CALLTEXT 128

static void rects(HWND list, int codes) {
    int item;
    int code;
    for (item = 0; item < 2; item++) {
        for (code = 0; code < codes; code++) {
            RECT rect = {0, 0, 0, 0};
            int got;
            rect.left = code;
            got = (int)SendMessageA(list, LVM_FIRST + 14u, (WPARAM)item, (LPARAM)&rect);
            number(" rect item=", item);
            number(" code=", code);
            number(" got=", got);
            number(" left=", (int)rect.left);
            number(" top=", (int)rect.top);
            number(" right=", (int)rect.right);
            number(" bottom=", (int)rect.bottom);
            put("\r\n");
        }
    }
}

/* 項目 `item` の三つ目の列の文字 (LVM_SETITEMTEXTA)。 */
static void sub(HWND list, int item, const char *text) {
    Item entry = {0};
    entry.mask = 0x0001u;
    entry.subitem = 2;
    entry.text = text;
    SendMessageA(list, LVM_FIRST + 46u, (WPARAM)item, (LPARAM)&entry);
}

/* 項目を置いてから見せる一覧。`flags` で二つ目を選び、フォーカスを置き、長い文字にする。 */
static void listed(const char *name, HWND parent, DWORD style, void *images, HGDIOBJ font, int flags) {
    HWND list;
    put("== ");
    put(name);
    put("\r\n");
    list = CreateWindowExA(0, "SysListView32", "", style, 0, 0, WIDTH, HEIGHT, parent, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(list, 0);
    SendMessageA(list, LVM_FIRST + 54u, 0, 0x10);
    SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    if (images != NULL) SendMessageA(list, LVM_FIRST + 3u, 1, (LPARAM)images);
    column(list, 0, "Name", 100, 0);
    column(list, 1, "Size", 70, 1);
    column(list, 2, "Kind", 70, 0);
    if (flags & CALLBACKS) {
        int item;
        for (item = 0; item < 3; item++) {
            Item entry = {0};
            entry.mask = 0x0003u;
            entry.item = item;
            entry.text = (const char *)(LPARAM)-1;
            entry.image = -1;
            SendMessageA(list, LVM_FIRST + 7u, 0, (LPARAM)&entry);
            sub(list, item, (const char *)(LPARAM)-1);
        }
    } else if (flags & CALLTEXT) {
        int item;
        answering = 1;
        for (item = 0; item < 3; item++) {
            Item entry = {0};
            entry.mask = 0x0003u;
            entry.item = item;
            entry.text = (const char *)(LPARAM)-1;
            entry.image = item & 1;
            SendMessageA(list, LVM_FIRST + 7u, 0, (LPARAM)&entry);
            sub(list, item, (const char *)(LPARAM)-1);
        }
    } else {
    add(list, 0, "Docs", "10", 0);
    add(list, 1, (flags & LONG) != 0 ? "A file with a very long name.txt" : "Test", (flags & LONG) != 0 ? "123 456 789 012 345" : "2 048", 1);
    add(list, 2, "Add", "", 0);
    sub(list, 0, "dir");
    sub(list, 1, (flags & LONG) != 0 ? "a very long kind of file" : "text");
    }
    if (flags & (SELECTED | CARET | LONE)) {
        Item state = {0};
        state.state = (flags & CARET) != 0 ? 1 : (flags & LONE) != 0 ? 2 : 3;
        state.state_mask = 3;
        SendMessageA(list, LVM_FIRST + 43u, 1, (LPARAM)&state);
    }
    watching = 1;
    put("show\r\n");
    ShowWindow(list, 5);
    if (flags & FOCUSED) SetFocus(list);
    header_at("shown", list);
    UpdateWindow(list);
    if (flags & LIVE) {
        put("add\r\n");
        add(list, 3, "New", "7", 0);
        put("added\r\n");
        UpdateWindow(list);
    }
    watching = 0;
    /* 名前を親が持つ項目の選びの範囲 (code 3) は問わない。 */
    rects(list, (flags & CALLTEXT) != 0 ? 3 : 4);
    dumped(name, list);
    if (flags & FOCUSED) SetFocus(parent);
    DestroyWindow(list);
    answering = 0;
}

/* 隠れた一覧 (見せるまで見出しを置かない) と WS_VISIBLE の一覧の、拡張様式とフォントの順ごとの行の場所。 */
static void rows_at(const char *name, HWND parent, DWORD style, DWORD extended, int fonted, HGDIOBJ font) {
    HWND list;
    put("== ");
    put(name);
    put("\r\n");
    list = CreateWindowExA(0, "SysListView32", "", style, 0, 0, WIDTH, HEIGHT, parent, NULL, GetModuleHandleA(NULL), NULL);
    if (extended != 0) SendMessageA(list, LVM_FIRST + 54u, 0, (LPARAM)extended);
    if (fonted) SendMessageA(list, 0x0030u, (WPARAM)font, 0);
    column(list, 0, "Name", 140, 0);
    add(list, 0, "Docs", "", 0);
    add(list, 1, "Test", "", 0);
    rects(list, 4);
    ShowWindow(list, 5);
    header_at("shown", list);
    UpdateWindow(list);
    rects(list, 4);
    DestroyWindow(list);
}

static void run(void) {
    static const DWORD controls[2] = {8, 0x00000001u};
    BITMAPINFOHEADER header = {0};
    HWND parent;
    HDC dc;
    HBITMAP bitmap;
    void *images;
    HGDIOBJ font;
    DWORD fonts = 0;
    LPVOID bits;

    InitCommonControlsEx(controls);
    say("font.added=", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    font = CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 3, 0, "SakeDlg Probe"); /* NONANTIALIASED_QUALITY */
    {
        WNDCLASSA wc = {0};
        wc.proc = parent_proc;
        wc.instance = GetModuleHandleA(NULL);
        wc.background = (HBRUSH)6;
        wc.class_name = "SakeListShow";
        say("class=", (DWORD)(RegisterClassA(&wc) != 0));
    }
    parent = CreateWindowExA(0, "SakeListShow", "parent", 0x00CF0000u, 40, 40, 400, 220, NULL, NULL, GetModuleHandleA(NULL), NULL);
    ShowWindow(parent, 5);
    UpdateWindow(parent);
    header.size = sizeof header;
    header.width = WIDTH;
    header.height = -HEIGHT;
    header.planes = 1;
    header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    bitmap = CreateDIBSection(dc, &header, 0, &bits, NULL, 0);
    shot = (DWORD *)bits;
    canvas = dc;
    SelectObject(dc, bitmap);
    images = ImageList_Create(ICON, ICON, 0x21, 0, 1);
    ImageList_AddMasked(images, strip(dc, 0), 0x00FF00FFu);
    sized("visible in hidden, font first", parent, 1, 0, font);
    sized("visible in hidden, no font", parent, 0, 0, font);
    sized("visible in hidden, font late", parent, 0, 1, font);
    unicode = 1;
    sized("wide parent", parent, 1, 0, font);
    unicode = 0;
    scene("empty", parent, 0x46010241u, font);
    rows_at("hidden plain", parent, 0x46010241u, 0, 1, font);
    rows_at("hidden extended", parent, 0x46010241u, 0x10, 1, font);
    listed("items", parent, 0x46010241u, images, font, 0);
    listed("no images", parent, 0x46010241u, NULL, font, 0);
    listed("selected", parent, 0x46010241u, images, font, SELECTED);
    listed("selected always", parent, 0x46010249u, images, font, SELECTED);
    listed("focused", parent, 0x46010241u, images, font, SELECTED | FOCUSED);
    listed("caret", parent, 0x46010241u, images, font, FOCUSED | CARET);
    listed("lone selection", parent, 0x46010241u, images, font, FOCUSED | LONE);
    listed("callback text", parent, 0x46010241u, images, font, CALLTEXT);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listshow: start\r\n");
    run();
    put("listshow: end\r\n");
    ExitProcess(42);
}
