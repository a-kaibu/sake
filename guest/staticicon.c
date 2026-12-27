/*
 * ダイアログの SS_ICON の固定文 (user32。Castle of the Winds): 資源の番号と名前のアイコン、無い番号、空の文字、
 * SS_CENTERIMAGE・SS_REALSIZEIMAGE・SS_SUNKEN で、作った後の矩形と様式、STM_GETICON・STM_SETICON、描いた画素を書く。
 * 資源は guest/staticicon.rc。
 */
#include "winlog.h"

typedef unsigned short WORD;
typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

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
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HWND WINAPI CreateDialogIndirectParamA(HINSTANCE instance, const void *template_, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT int WINAPI GetWindowTextLengthA(HWND hwnd);
IMPORT UINT WINAPI SendInput(UINT count, const void *inputs, int size);

#define WIDTH 540
#define HEIGHT 120
#define SHOWN 72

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

/* 360x70 単位の隠れたポップアップ。 */
static void begin_template(WORD count) {
    static const char face[] = "MS Shell Dlg";
    int i;
    used = 0;
    dword(0x80000040u);
    dword(0);
    word(count);
    word(0);
    word(0);
    word(360);
    word(70);
    word(0);
    word(0);
    word(0);
    word(8);
    for (i = 0; i < (int)sizeof(face); i++) {
        word((WORD)face[i]);
    }
}

typedef struct {
    DWORD style;
    WORD x;
    WORD units;
    WORD ordinal;
    const char *name;
} Item;

static const Item ITEMS[] = {
    {0x50000003u, 2, 10, 323, NULL},  {0x50000003u, 44, 10, 0, "SECOND"}, {0x50000003u, 86, 10, 999, NULL},
    {0x50000003u, 128, 10, 0, ""},    {0x50000203u, 170, 36, 323, NULL},  {0x50000803u, 212, 10, 323, NULL},
    {0x50001003u, 254, 10, 323, NULL},  {0x50000003u, 296, 10, 0, "BOTH"},
    {0x50000003u, 320, 10, 0, "#323"},
};

#define COUNT ((int)(sizeof(ITEMS) / sizeof(ITEMS[0])))

static void add_item(const Item *item, int id) {
    const char *at = item->name;
    if (used & 1) {
        word(0);
    }
    dword(item->style);
    dword(0);
    word(item->x);
    word(2);
    word(item->units);
    word(item->units);
    word((WORD)id);
    word(0xFFFF);
    word(0x0082);
    if (at == NULL) {
        word(0xFFFF);
        word(item->ordinal);
    } else {
        while (*at != 0) {
            word((WORD)*at++);
        }
        word(0);
    }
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

/* タブで移れる既定の押しボタン (番号 100)。 */
static void add_button(void) {
    if (used & 1) {
        word(0);
    }
    dword(0x50010001u);
    dword(0);
    word(2);
    word(52);
    word(30);
    word(12);
    word(100);
    word(0xFFFF);
    word(0x0080);
    word(0);
    word(0);
}

static HWND owner;

static void put_number(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* 子の矩形 (ダイアログのクライアント座標)。 */
static RECT area_of(HWND child) {
    RECT window = {0, 0, 0, 0};
    RECT client = {0, 0, 0, 0};
    RECT origin = {0, 0, 0, 0};
    GetWindowRect(child, &window);
    GetWindowRect(owner, &origin);
    GetClientRect(owner, &client);
    window.left -= origin.left + (origin.right - origin.left - client.right) / 2;
    window.right -= origin.left + (origin.right - origin.left - client.right) / 2;
    window.top -= origin.top + (origin.bottom - origin.top - client.bottom) / 2;
    window.bottom -= origin.top + (origin.bottom - origin.top - client.bottom) / 2;
    return window;
}

static void state(const char *name, int index, HWND child) {
    const RECT area = area_of(child);
    put(name);
    put_number(" item", (DWORD)index);
    put_number(" left", (DWORD)area.left);
    put_number(" top", (DWORD)area.top);
    put_number(" width", (DWORD)(area.right - area.left));
    put_number(" height", (DWORD)(area.bottom - area.top));
    put_number(" style", (DWORD)GetWindowLongA(child, -16));
    put_number(" exstyle", (DWORD)GetWindowLongA(child, -20));
    put_number(" icon", SendMessageA(child, 0x0171u, 0, 0) != 0);
    put_number(" length", (DWORD)GetWindowTextLengthA(child));
    put("\r\n");
}

/* 子の矩形の中の画素を、同じ色の続く数で書く。 */
static void draw(int index, HWND child) {
    static DWORD *bits;
    static HANDLE memory;
    const RECT area = area_of(child);
    HANDLE dc = GetDC(owner);
    int x;
    int y;
    if (memory == NULL) {
        BITMAPINFO1 info = {40, WIDTH, -HEIGHT, 1, 32, 0, 0, 0, 0, 0, 0, {0}};
        memory = CreateCompatibleDC(dc);
        SelectObject(memory, CreateDIBSection(NULL, &info, 0, (void **)&bits, NULL, 0));
    }
    BitBlt(memory, 0, 0, WIDTH, HEIGHT, dc, 0, 0, 0x00CC0020u);
    GdiFlush();
    ReleaseDC(owner, dc);
    put_number("draw", (DWORD)index);
    put("\r\n");
    for (y = area.top; y < area.bottom && y < area.top + SHOWN && y < HEIGHT; y++) {
        const DWORD *row = &bits[y * WIDTH];
        for (x = area.left; x < area.right && x < area.left + SHOWN && x < WIDTH;) {
            const DWORD color = row[x] & 0xFFFFFFu;
            int run = 0;
            while (x < area.right && x < area.left + SHOWN && x < WIDTH && (row[x] & 0xFFFFFFu) == color) {
                x++;
                run++;
            }
            put_hex(color);
            put_number("x", (DWORD)run);
            put(" ");
        }
        put("\r\n");
    }
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)hwnd;
    (void)wparam;
    (void)lparam;
    return msg == 0x0007u;
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    HICON second;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("staticicon: start\r\n");
    begin_template((WORD)(COUNT + 1));
    for (i = 0; i < COUNT; i++) {
        add_item(&ITEMS[i], 10 + i);
    }
    add_button();
    owner = CreateDialogIndirectParamA(module, template_, NULL, dialog_proc, 0);
    put_number("dialog", owner != NULL);
    put("\r\n");
    MoveWindow(owner, 40, 40, WIDTH, HEIGHT, FALSE);
    for (i = 0; i < COUNT; i++) {
        state("made", i, GetDlgItem(owner, 10 + i));
    }
    take_last_input();
    ShowWindow(owner, 5);
    SetForegroundWindow(owner);
    UpdateWindow(owner);
    for (i = 0; i < COUNT; i++) {
        UpdateWindow(GetDlgItem(owner, 10 + i));
    }
    for (i = 0; i < COUNT; i++) {
        draw(i, GetDlgItem(owner, 10 + i));
    }
    second = LoadIconA(module, "SECOND");
    put_number("set", SendMessageA(GetDlgItem(owner, 13), 0x0170u, (WPARAM)second, 0) != 0);
    put("\r\n");
    state("after", 3, GetDlgItem(owner, 13));
    UpdateWindow(GetDlgItem(owner, 13));
    draw(3, GetDlgItem(owner, 13));
    put("staticicon: end\r\n");
    ExitProcess(42);
}
