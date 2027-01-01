/*
 * SysTreeView32 が何を描くかを問うゲスト。WM_PRINTCLIENT と WM_PAINT の wParam にメモリの DC を渡して描いた画素と、描く間に
 * 親が受けるメッセージを書く。画素の書き方は guest/treepixels.h。
 */
#include "treepixels.h"

/* NMCUSTOMDRAW と NMTVCUSTOMDRAW の、NMHDR の後の欄。 */
typedef struct {
    DWORD stage;
    HDC dc;
    LONG edges[4];
    UINT_PTR spec;
    UINT state;
    LPARAM param;
    DWORD text;
    DWORD background;
} Draw;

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
                /* NMTVCUSTOMDRAW (dwDrawStage からの欄)。DC のハンドル (語 1) は書かない。 */
                const Draw *draw = (const Draw *)(notify + 1);
                DWORD words[11];
                int at;
                words[0] = draw->stage;
                words[1] = 0;
                words[2] = (DWORD)draw->edges[0];
                words[3] = (DWORD)draw->edges[1];
                words[4] = (DWORD)draw->edges[2];
                words[5] = (DWORD)draw->edges[3];
                words[6] = 0;
                words[7] = draw->state;
                words[8] = (DWORD)draw->param;
                words[9] = draw->text;
                words[10] = draw->background;
                field("stage", words[0]);
                field("same", (DWORD)(draw->dc == memory));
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
    insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, "hollow", 9, 1);
    insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, "", 10, 0);
    insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, "gjpqy|", 11, 0);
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
