/*
 * ScrollBar クラスの子が親へ送るメッセージと、矢印・溝・つまみの押し下げで届く WM_VSCROLL (user32。Castle of the Winds)。
 *
 * 見える窓の子の縦の棒に、作る・見せる・SetScrollRange・SetScrollPos・無効にする・焦点と、WM_LBUTTONUP を投函してから送る
 * WM_LBUTTONDOWN (押し下げの輪は投函したメッセージで終わる) を順に行い、持ち主と棒に届くメッセージ (guest/winlog.h) と
 * WM_VSCROLL の引数を書く。
 */
#include "winlog.h"

#define LOWORD(value) ((value) & 0xFFFFu)

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetScrollRange(HWND hwnd, int bar, int min, int max, BOOL redraw);
IMPORT int WINAPI SetScrollPos(HWND hwnd, int bar, int pos, BOOL redraw);
IMPORT int WINAPI GetScrollPos(HWND hwnd, int bar);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define SB_CTL 2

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
    DWORD used;
    DWORD important;
    DWORD colors[1];
} BITMAPINFO1;

IMPORT HANDLE WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);
IMPORT HANDLE WINAPI CreateCompatibleDC(HANDLE dc);
IMPORT HANDLE WINAPI CreateDIBSection(HANDLE dc, const BITMAPINFO1 *info, UINT usage, void **bits, HANDLE section, DWORD offset);
IMPORT HANDLE WINAPI SelectObject(HANDLE dc, HANDLE object);
IMPORT BOOL WINAPI BitBlt(HANDLE to, int x, int y, int cx, int cy, HANDLE from, int from_x, int from_y, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);
#define WIDTH 40
#define HEIGHT 120

typedef struct {
    int x;
    int y;
    int cx;
    int cy;
} Item;

static const Item BAR = {10, 10, 17, 100};

static void put_number(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_dec(int value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(&digits[at]);
}


typedef unsigned short WORD;
typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT HWND WINAPI CreateDialogIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

/* DLGTEMPLATE (旧い形)。WORD の列で作り、項目は番地の 4 バイトの境界に置く。 */
static __attribute__((aligned(4))) WORD template_[1024];
static int used;

static void word(WORD value) {
    template_[used++] = value;
}

static void dword(DWORD value) {
    word((WORD)value);
    word((WORD)(value >> 16));
}

/* 300x200 単位の隠れたポップアップに ScrollBar の項目を置く。 */
static void begin_template(WORD count) {
    used = 0;
    dword(0x80000040u);
    dword(0);
    word(count);
    word(0);
    word(0);
    word(300);
    word(200);
    word(0);
    word(0);
    word(0);
    word(8);
    word(77);
    word(83);
    word(32);
    word(83);
    word(104);
    word(101);
    word(108);
    word(108);
    word(32);
    word(68);
    word(108);
    word(103);
    word(0);
}

static void add_item(DWORD style, int id) {
    if (used & 1) {
        word(0);
    }
    dword(style);
    dword(0);
    word(0);
    word(0);
    word(10);
    word(10);
    word((WORD)id);
    word(0xFFFF);
    word(0x0084);
    word(0);
    word(0);
}

typedef struct {
    DWORD type;
    unsigned short vk;
    unsigned short scan;
    DWORD flags;
    DWORD time;
    DWORD extra;
    DWORD union_rest[2];
} KEY_INPUT;

IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);

/* このプロセスが最後の入力を受けたことにする (Shift の押しと離し。Windows 実機はそうしないと SetForegroundWindow を拒む)。 */
static void take_last_input(void) {
    static KEY_INPUT inputs[2];
    inputs[0].type = 1;
    inputs[0].vk = 0x10;
    inputs[1].type = 1;
    inputs[1].vk = 0x10;
    inputs[1].flags = 2;
    SendInput(2, inputs, sizeof(KEY_INPUT));
}

static HWND bar;

/* 窓のクライアントの画素を写し、子の長方形を書く。 */
static void draw(HWND window, int index) {
    static DWORD *bits;
    static HANDLE memory;
    static DWORD last[WIDTH];
    const Item *item = &BAR;
    HANDLE dc = GetDC(window);
    int x;
    int y;
    if (memory == NULL) {
        BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
        memory = CreateCompatibleDC(dc);
        SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    }
    BitBlt(memory, 0, 0, WIDTH, HEIGHT, dc, 0, 0, 0x00CC0020u);
    GdiFlush();
    ReleaseDC(window, dc);
    put_number("draw", (DWORD)index);
    put("\r\n");
    for (y = 0; y < item->cy; y++) {
        const DWORD *row = &bits[(item->y + y) * WIDTH + item->x];
        int equal = y != 0;
        for (x = 0; equal && x < item->cx; x++) {
            equal = (row[x] & 0xFFFFFFu) == last[x];
        }
        if (equal) {
            put("=\r\n");
            continue;
        }
        for (x = 0; x < item->cx;) {
            DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < item->cx && (row[x] & 0xFFFFFFu) == color) {
                last[x] = color;
                x++;
                run++;
            }
            put(color == 0xF0F0F0u ? "." : color == 0 ? "#" : color == 0xFFFFFFu ? "W" : color == 0xE3E3E3u ? "l" : color == 0xA0A0A0u ? "s" : color == 0x696969u ? "d" : "?");
            if (color != 0xF0F0F0u && color != 0 && color != 0xFFFFFFu && color != 0xE3E3E3u && color != 0xA0A0A0u && color != 0x696969u) {
                put_hex(color);
            }
            put_dec(run);
            put(" ");
        }
        put("\r\n");
    }
}

IMPORT DWORD WINAPI GetTickCount(void);

typedef struct {
    DWORD type;
    LONG dx;
    LONG dy;
    DWORD data;
    DWORD flags;
    DWORD time;
    DWORD extra;
} MOUSE_INPUT;

IMPORT int WINAPI GetSystemMetrics(int index);

IMPORT BOOL WINAPI KillTimer(HWND hwnd, UINT_PTR id);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI GetCaretPos(POINT *point);

/* フォーカスが `window` にあるかと、キャレットの位置を書き、窓の絵を写す。 */
static void after_press(const char *name, HWND window) {
    POINT caret = {0, 0};
    put_value("focused", (DWORD)(GetFocus() == window));
    GetCaretPos(&caret);
    put_value(" caret_x", (DWORD)caret.x);
    put_value(" caret_y", (DWORD)caret.y);
    put(name);
    put("\r\n");
    draw(GetParent(window), 9);
}

/* 画面の (x, y) へ動かし、flags があればそのボタンの出来事を続けて送る。 */
static void mouse(int x, int y, DWORD flags) {
    static MOUSE_INPUT input;
    input.type = 0;
    input.dx = (LONG)((x * 65535 + 65535 / 2) / GetSystemMetrics(0));
    input.dy = (LONG)((y * 65535 + 65535 / 2) / GetSystemMetrics(1));
    input.flags = 0x8001u;
    SendInput(1, &input, sizeof(input));
    if (flags != 0) {
        input.dx = 0;
        input.dy = 0;
        input.flags = flags;
        SendInput(1, &input, sizeof(input));
    }
}



static int held;

/* 実の左ボタンを押していれば離し、押していなければ離したメッセージを投函する。 */
static void release(void) {
    if (held) {
        held = 0;
        mouse(58, 145, 0x0004u);
    } else {
        PostMessageA(bar, 0x0202u, 0, 0);
    }
}

/* 押し続ける間の知らせを数え、この数で離す (0 なら数えない)。 */
static int release_at;
static int told;

#define TICKS 4
static DWORD ticks[TICKS];

/* ドラッグの手順: 画面の (x, y) へ動かし、flags のボタンの出来事を送る。WM_TIMER ごとに一つ行う。 */
typedef struct {
    int x;
    int y;
    DWORD flags;
} Drag;

static const Drag DRAG[] = {
    {58, 105, 0},  {58, 115, 0},  {300, 115, 0}, {58, 100, 0},  {202, 115, 0}, {58, 100, 0},  {204, 115, 0},
    {58, 100, 0},  {58, 18, 0},   {58, 100, 0},  {58, 14, 0},   {58, 100, 0},  {58, 182, 0},  {58, 100, 0},
    {58, 186, 0},  {58, 100, 0},  {58, 130, 0x0004u},
};

static int dragged;

static void drag_step(HWND window) {
    if (dragged < (int)(sizeof(DRAG) / sizeof(DRAG[0]))) {
        put_value("step", (DWORD)dragged);
        put("\r\n");
        mouse(DRAG[dragged].x, DRAG[dragged].y, DRAG[dragged].flags);
        dragged++;
    } else {
        KillTimer(window, 2);
    }
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    /* WM_SETFOCUS は自分で受け、ダイアログの既定の処理にフォーカスを移させない。 */
    if (msg == 0x0007u) {
        return 1;
    }
    if (msg == 0x0113u && wparam == 2) {
        drag_step(hwnd);
        return 0;
    }
    if (msg == 0x0113u) {
        release();
        return 0;
    }
    if (logging && (msg == 0x0115u || msg == 0x0114u)) {
        put_window(msg == 0x0115u ? "vscroll" : "hscroll", hwnd);
        put_value(" wparam", (DWORD)wparam);
        put_window(" bar", (HWND)lparam);
        put_value(" pos", (DWORD)GetScrollPos(bar, SB_CTL));
        put("\r\n");
        if (release_at != 0 && LOWORD(wparam) != 8) {
            if (told < TICKS) {
                ticks[told] = GetTickCount();
            }
            told++;
            if (release_at == 1) {
                draw(hwnd, told);
            }
            if (told == release_at) {
                release();
            }
        }
        return 0;
    }
    if (logging && (msg == 0x0137u || msg == 0x0210u || msg == 0x0007u || msg == 0x0008u)) {
        put_value("msg", msg);
        put_window(" bar", (HWND)lparam);
        put("\r\n");
    }
    return 0;
}

/* (x, y) を押して離す。 */
static void press(const char *name, int x, int y) {
    LPARAM at = (LPARAM)((y << 16) | x);
    call_begin(name);
    PostMessageA(bar, 0x0202u, 0, at);
    call_end(name, (DWORD)SendMessageA(bar, 0x0201u, 1, at));
    drain();
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    HWND owner;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("scrollmsg: start\r\n");
    begin_template(2);
    add_item(0x50010001u, 7);
    add_item(0x50000001u, 8);
    owner = CreateDialogIndirectParamA(module, template_, NULL, dialog_proc, 0);
    MoveWindow(owner, 40, 40, 320, 240, FALSE);
    bar = GetDlgItem(owner, 7);
    MoveWindow(bar, 10, 10, 17, 100, FALSE);
    MoveWindow(GetDlgItem(owner, 8), 40, 10, 17, 100, FALSE);
    name_next(0, "owner");
    watch(0, owner, "owner");
    watch(1, bar, "bar");
    take_last_input();
    ShowWindow(owner, 5);
    SetForegroundWindow(owner);
    drain();
    on_screen = 1;
    logging = 1;
    call_begin("range");
    call_end("range", (DWORD)SetScrollRange(bar, SB_CTL, 0, 100, TRUE));
    drain();
    call_begin("pos");
    call_end("pos", (DWORD)SetScrollPos(bar, SB_CTL, 50, TRUE));
    drain();
    call_begin("quiet");
    call_end("quiet", (DWORD)SetScrollPos(bar, SB_CTL, 40, FALSE));
    drain();
    release_at = 1;
    release_at = 0;
    press("up.plain", 8, 5);
    after_press(" up.plain", bar);
    release_at = 1;
    told = 0;
    press("up.drawn", 8, 5);
    after_press(" up.drawn", bar);
    told = 0;
    press("page.drawn", 8, 75);
    after_press(" page.drawn", bar);
    told = 0;
    release_at = 4;
    held = 1;
    SetTimer(GetParent(bar), 1, 3000, NULL);
    call_begin("hold");
    mouse(58, 145, 0x0002u);
    drain();
    release();
    drain();
    call_end("hold", 0);
    KillTimer(GetParent(bar), 1);
    /* 間隔の長さそのものは実行ごとに変わるので、最初の待ちが繰り返しより長いことだけを書く。 */
    put_value("first_gap_long", ticks[1] - ticks[0] >= 300);
    put_value(" next_gaps_short", ticks[2] - ticks[1] < 200 && ticks[3] - ticks[2] < 200);
    put("\r\n");
    release_at = 0;
    press("up", 8, 5);
    press("down", 8, 95);
    press("page_up", 8, 25);
    press("page_down", 8, 75);
    press("thumb", 8, 44);
    SetScrollPos(bar, SB_CTL, 40, TRUE);
    call_begin("drag");
    mouse(58, 95, 0x0002u);
    SetTimer(GetParent(bar), 2, 100, NULL);
    drain();
    /* 手順を終えたタイマーは次の回で自分を消すので、その回が後の節に届かないようにここで消す。 */
    KillTimer(GetParent(bar), 2);
    call_end("drag", (DWORD)GetScrollPos(bar, SB_CTL));
    call_begin("click.real");
    mouse(58, 55, 0x0002u);
    mouse(58, 55, 0x0004u);
    drain();
    call_end("click.real", 0);
    after_press(" click.real", bar);
    call_begin("disable");
    call_end("disable", (DWORD)EnableWindow(bar, FALSE));
    drain();
    press("disabled", 8, 5);
    call_begin("enable");
    call_end("enable", (DWORD)EnableWindow(bar, TRUE));
    drain();
    {
        HWND first = bar;
        bar = GetDlgItem(GetParent(first), 8);
        SetFocus(GetParent(first));
        drain();
        release_at = 0;
        press("no_tab", 8, 5);
        after_press(" no_tab", bar);
        bar = first;
        SetFocus(GetParent(first));
        drain();
    }
    call_begin("focus");
    call_end("focus", SetFocus(bar) != NULL);
    drain();
    call_begin("blur");
    call_end("blur", SetFocus(owner) != NULL);
    drain();
    logging = 0;
    put("scrollmsg: end\r\n");
    ExitProcess(42);
}
