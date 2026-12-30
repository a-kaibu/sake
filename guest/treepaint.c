/*
 * SysTreeView32 が何を描くかを問うゲスト。WM_PRINTCLIENT と WM_PAINT の wParam にメモリの DC を渡して描いた画素と、描く間に
 * 親が受けるメッセージを書く。画素は行ごとに (字 数) の並びで、前の行と同じ行は "=" だけを書く。字は名前の欄の内側 t、白 W、黒 K、窓の灰 B、
 * 影の灰 G、選びの青 H、塗っていない緑 . で、他の色は <rrggbb>。
 */
#include "treeprobe.h"

#define WIDTH 140
#define HEIGHT 100

static DWORD *pixels;
static HDC memory;
/* 親が WM_CTLCOLOREDIT で文字と地の色を替えるか。 */
static BOOL tinted;
static HBRUSH tint;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        put("  parent");
        field("msg", msg);
        if (msg == WM_NOTIFY) {
            const Notify *notify = (const Notify *)lparam;
            field("code", notify->code);
            if (notify->code == 0xFFFFFFF4u) {
                /* NMTVCUSTOMDRAW。DC のハンドル (語 1) は書かない。 */
                const DWORD *words = (const DWORD *)(notify + 1);
                int at;
                field("stage", words[0]);
                field("same", (DWORD)((HDC)words[1] == memory));
                /* 矩形、状態、lParam、文字と地の色。dwItemSpec と iLevel は描き始めでは定まらないので書かない。 */
                for (at = 2; at < 11; at++) {
                    if (at == 6) {
                        continue;
                    }
                    put(" ");
                    put_hex(words[at]);
                }
            }
        }
        put("\r\n");
    }
    if (tinted && msg == 0x0133u) {
        SetTextColor((HDC)wparam, 0x0000C0u);
        SetBkColor((HDC)wparam, 0xC0FFC0u);
        return (LRESULT)tint;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void colour(DWORD value) {
    static const DWORD known[7] = {0xFFFFFFu, 0x000000u, 0xF0F0F0u, 0xA0A0A0u, 0x0078D7u, 0x00FF00u, 0x01000000u};
    static const char *names[7] = {"W", "K", "B", "G", "H", ".", "t"};
    int at;
    for (at = 0; at < 7; at++) {
        if (value == known[at]) {
            put(names[at]);
            return;
        }
    }
    put("<");
    for (at = 20; at >= 0; at -= 4) {
        char digit[2];
        digit[0] = "0123456789abcdef"[(value >> at) & 15u];
        digit[1] = 0;
        put(digit);
    }
    put(">");
}

static void decimal(int value) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(digits + at);
}

/*
 * 名前の欄の内側 (縁の 1 画素を除く) の印。字の画素は書かない (MessageBox の書体の Segoe UI は字の命令を実行できず、
 * 画素が実機と違う)。
 */
static BYTE lettered[WIDTH * HEIGHT];

static void mask(void) {
    int at;
    int x;
    int y;
    for (at = 0; at < WIDTH * HEIGHT; at++) {
        lettered[at] = 0;
    }
    for (at = 0; at < 16; at++) {
        union {
            HANDLE item;
            RECT rect;
        } into;
        if (items[at] == NULL) {
            continue;
        }
        into.item = items[at];
        if (!SendMessageA(tree, 0x1104u, TRUE, (LPARAM)&into.rect)) {
            continue;
        }
        for (y = into.rect.top + 1; y < into.rect.bottom - 1; y++) {
            for (x = into.rect.left + 1; x < into.rect.right - 1; x++) {
                if (x >= 0 && x < WIDTH && y >= 0 && y < HEIGHT) {
                    lettered[y * WIDTH + x] = 1;
                }
            }
        }
    }
}

static DWORD shade(int x, int y) {
    int at = y * WIDTH + x;
    return lettered[at] ? 0x01000000u : pixels[at] & 0xFFFFFFu;
}

static BOOL same_row(int a, int b) {
    int x;
    for (x = 0; x < WIDTH; x++) {
        if (shade(x, a) != shade(x, b)) {
            return FALSE;
        }
    }
    return TRUE;
}

static void dump(void) {
    int y;
    mask();
    GdiFlush();
    for (y = 0; y < HEIGHT; y++) {
        int x = 0;
        if (y != 0 && same_row(y, y - 1)) {
            put("=\r\n");
            continue;
        }
        while (x < WIDTH) {
            DWORD value = shade(x, y);
            int count = 1;
            while (x + count < WIDTH && shade(x + count, y) == value) {
                count++;
            }
            colour(value);
            decimal(count);
            x += count;
        }
        put("\r\n");
    }
}

static void clear(void) {
    HBRUSH back = CreateSolidBrush(0x0000FF00u);
    RECT all = {0, 0, WIDTH, HEIGHT};
    FillRect(memory, &all, back);
    DeleteObject(back);
}

static void painted(const char *name, UINT message, LPARAM flags) {
    DWORD answer;
    put("== ");
    put(name);
    field("msg", message);
    put("\r\n");
    clear();
    logging = TRUE;
    answer = (DWORD)SendMessageA(tree, message, (WPARAM)memory, flags);
    logging = FALSE;
    line("  answer", answer);
    dump();
}

static void scene(const char *name) {
    painted(name, 0x0318u, 4);
}

static void styled(HWND parent, const char *name, DWORD style) {
    create(parent, style, WIDTH, HEIGHT);
    fill();
    expand(1);
    select_item(9, 4);
    scene(name);
    DestroyWindow(tree);
}

static void states(HWND parent) {
    create(parent, 0x0007u, WIDTH, HEIGHT);
    scene("empty");
    fill();
    scene("closed");
    painted("closed.paint", 0x000Fu, 0);
    expand(1);
    expand(5);
    scene("open");
    select_item(9, 4);
    SetFocus(tree);
    scene("selected.focused");
    select_item(8, 6);
    scene("drophilite");
    select_item(8, 0);
    SetFocus(parent);
    scene("selected.unfocused");
    select_item(5, 5);
    scene("scrolled");
    DestroyWindow(tree);
}

static void hollow(HWND parent) {
    create(parent, 0x0007u, WIDTH, HEIGHT);
    insert((HANDLE)0xFFFF0000u, "hollow", 9, 1);
    insert((HANDLE)0xFFFF0000u, "", 10, 0);
    insert((HANDLE)0xFFFF0000u, "gjpqy|", 11, 0);
    select_item(9, 10);
    SetFocus(tree);
    scene("hollow");
    SetFocus(parent);
    DestroyWindow(tree);
}

static void coloured(HWND parent) {
    create(parent, 0x0007u, WIDTH, HEIGHT);
    fill();
    expand(1);
    select_item(9, 4);
    tint = CreateSolidBrush(0xFFC0C0u);
    tinted = TRUE;
    SetFocus(tree);
    scene("tinted.focused");
    painted("tinted.erase", 0x0014u, 0);
    SetFocus(parent);
    scene("tinted.unfocused");
    tinted = FALSE;
    DeleteObject(tint);
    painted("erase", 0x0014u, 0);
    DestroyWindow(tree);
}

static void visible(void) {
    HWND shown = CreateWindowExA(0, "SakeTreeParent", "", 0x00CF0000u, 0, 0, 200, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    HDC screen;
    RECT client;
    MSG msg;
    ShowWindow(shown, 5);
    create(shown, 0x10000007u, WIDTH, HEIGHT);
    fill();
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
    put("== visible\r\n");
    clear();
    GetClientRect(tree, &client);
    screen = GetDC(tree);
    BitBlt(memory, 0, 0, client.right, client.bottom, screen, 0, 0, SRCCOPY);
    ReleaseDC(tree, screen);
    dump();
    SetFocus(tree);
    select_item(9, 2);
    expand(3);
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
    put("== visible.changed\r\n");
    clear();
    screen = GetDC(tree);
    BitBlt(memory, 0, 0, client.right, client.bottom, screen, 0, 0, SRCCOPY);
    ReleaseDC(tree, screen);
    dump();
    DestroyWindow(shown);
}

void entry(void) {
    BITMAPINFOHEADER header = {0};
    LPVOID bits;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("treepaint: start\r\n");
    parent = parent_window(proc, 0x00CF0000u);
    header.size = sizeof header;
    header.width = WIDTH;
    header.height = -HEIGHT;
    header.planes = 1;
    header.bit_count = 32;
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateDIBSection(memory, &header, 0, &bits, NULL, 0));
    pixels = (DWORD *)bits;
    visible();
    states(parent);
    styled(parent, "plain", 0x0000u);
    styled(parent, "buttons", 0x0001u);
    styled(parent, "lines", 0x0002u);
    styled(parent, "buttons.lines", 0x0003u);
    styled(parent, "buttons.root", 0x0005u);
    styled(parent, "showsel", 0x0027u);
    hollow(parent);
    coloured(parent);
    put("treepaint: end\r\n");
    ExitProcess(42);
}
