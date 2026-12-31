/*
 * SysListView32 の項目の像の番号 (LVIF_IMAGE の iImage) を問うゲスト。
 *
 * 隠れた一覧に、像の番号を持つ項目・持たない項目・I_IMAGECALLBACK の項目を W で足して読み、替えて読む (7-Zip File Manager は
 * 文字を LPSTR_TEXTCALLBACK、像を番号で足す)。親が受けた LVN_GETDISPINFOW の欄を書き、像の番号には 5 を返す。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, HMENU menu, HINSTANCE instance, void *param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define LVM_GETITEMW 0x104Bu
#define LVM_SETITEMW 0x104Cu
#define LVM_INSERTITEMW 0x104Du
#define LVM_INSERTCOLUMNW 0x1061u
#define LVN_GETDISPINFOW 0xFFFFFF4Fu
#define LVN_GETDISPINFOA 0xFFFFFF6Au
#define ICC_LISTVIEW_CLASSES 0x0001u
#define LVIF_TEXT 1u
#define LVIF_IMAGE 2u
#define LVIF_PARAM 4u

typedef struct {
    UINT mask;
    int item;
    int subitem;
    UINT state;
    UINT state_mask;
    void *text;
    int text_max;
    int image;
    LPARAM param;
} Item;

typedef struct {
    HWND from;
    WPARAM id;
    UINT code;
    Item item;
} DispInfo;

typedef struct {
    UINT mask;
    int format;
    int cx;
    const void *text;
    int text_max;
    int subitem;
    int image;
    int order;
} Head;

static HWND list;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x004Eu) {
        DispInfo *info = (DispInfo *)lparam;
        if (info->code == LVN_GETDISPINFOW || info->code == LVN_GETDISPINFOA) {
            static WCHAR text[] = {'t', 0};
            put_value("  asked code", info->code);
            put_value(" mask", info->item.mask);
            put_value(" item", (DWORD)info->item.item);
            put_value(" param", (DWORD)info->item.param);
            put("\r\n");
            if (info->item.mask & LVIF_IMAGE) {
                info->item.image = 5;
            }
            if (info->item.mask & LVIF_TEXT) {
                info->item.text = text;
            }
        } else {
            const DWORD *words = (const DWORD *)lparam;
            put_value("  told code", info->code);
            put_value(" item", words[3]);
            put_value(" changed", words[7]);
            put("\r\n");
        }
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void send(const char *name, UINT message, UINT mask, int row, int image) {
    static const WCHAR text[] = {'i', 0};
    Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
    item.mask = mask;
    item.item = row;
    item.text = (void *)text;
    item.image = image;
    item.param = 7;
    put(name);
    put_value(" answer", (DWORD)SendMessageW(list, message, 0, (LPARAM)&item));
    put("\r\n");
}

static void got(const char *name, int row) {
    Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
    DWORD answer;
    item.mask = LVIF_IMAGE;
    item.item = row;
    item.image = 0x1234;
    put(name);
    put("\r\n");
    answer = (DWORD)SendMessageW(list, LVM_GETITEMW, 0, (LPARAM)&item);
    put_value("  answer", answer);
    put_value(" image", (DWORD)item.image);
    put("\r\n");
}

/* 文字と像をどちらも親に問う項目を足して、両方を読む。 */
static void both(int row) {
    static WCHAR room[8];
    Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
    DWORD answer;
    item.mask = LVIF_TEXT | LVIF_IMAGE | LVIF_PARAM;
    item.item = row;
    item.text = (void *)-1;
    item.image = -1;
    item.param = 9;
    put("both");
    put_value(" answer", (DWORD)SendMessageW(list, LVM_INSERTITEMW, 0, (LPARAM)&item));
    put("\r\n");
    item.mask = LVIF_TEXT | LVIF_IMAGE;
    item.text = room;
    item.text_max = 8;
    item.image = 0;
    put("get.both\r\n");
    answer = (DWORD)SendMessageW(list, LVM_GETITEMW, 0, (LPARAM)&item);
    put_value("  answer", answer);
    put_value(" image", (DWORD)item.image);
    put_value(" first", (DWORD)((WCHAR *)item.text)[0]);
    put("\r\n");
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    static const WCHAR cls[] = {'S', 'y', 's', 'L', 'i', 's', 't', 'V', 'i', 'e', 'w', '3', '2', 0};
    static const WCHAR head[] = {'c', 0};
    const Head column = {6, 0, 80, head, 0, 0, 0, 0};
    WNDCLASSA wc = {0, proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeIconParent"};
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    InitCommonControlsEx(init);
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeIconParent", "parent", 0x00CF0000u, 0, 0, 500, 300, NULL, NULL, wc.instance, NULL);
    list = CreateWindowExW(0, cls, NULL, 0x40000001u, 0, 0, 400, 200, parent, (HMENU)7, wc.instance, NULL);
    SendMessageW(list, LVM_INSERTCOLUMNW, 0, (LPARAM)&column);
    send("numbered", LVM_INSERTITEMW, LVIF_TEXT | LVIF_IMAGE | LVIF_PARAM, 0, 14);
    send("unnumbered", LVM_INSERTITEMW, LVIF_TEXT, 1, 9);
    send("asked", LVM_INSERTITEMW, LVIF_TEXT | LVIF_IMAGE, 2, -1);
    got("get.numbered", 0);
    got("get.unnumbered", 1);
    got("get.asked", 2);
    got("get.asked.again", 2);
    send("set", LVM_SETITEMW, LVIF_IMAGE, 1, 3);
    got("get.set", 1);
    send("set.same", LVM_SETITEMW, LVIF_IMAGE, 1, 3);
    send("set.asked", LVM_SETITEMW, LVIF_IMAGE, 0, -1);
    got("get.set.asked", 0);
    both(3);
    ExitProcess(42);
}
