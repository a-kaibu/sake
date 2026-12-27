/*
 * SysListView32 の像のリストと拡張の様式と、行の寸法と、壊したときの像のリストを問うゲスト。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT void *WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);
IMPORT int WINAPI ImageList_AddMasked(void *list, void *bitmap, DWORD mask);
IMPORT int WINAPI ImageList_GetImageCount(void *list);
IMPORT BOOL WINAPI ImageList_Destroy(void *list);
IMPORT void *WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *bytes);

#define WS_CHILD 0x40000000u
#define LVS_REPORT 0x0001u
#define LVS_SHAREIMAGELISTS 0x0040u
#define LVM_GETIMAGELIST 0x1002u
#define LVM_SETIMAGELIST 0x1003u
#define LVM_INSERTITEMA 0x1007u
#define LVM_GETITEMRECT 0x100Eu
#define LVM_INSERTCOLUMNA 0x101Bu
#define LVM_HITTEST 0x1012u
#define LVM_GETTOPINDEX 0x1027u
#define LVM_GETCOUNTPERPAGE 0x1028u
#define LVM_SETEXTENDEDLISTVIEWSTYLE 0x1036u
#define LVM_GETEXTENDEDLISTVIEWSTYLE 0x1037u

typedef struct {
    UINT mask;
    int format;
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
    char *text;
    int text_max;
    int image;
    LPARAM param;
} Item;

static HWND list;
static void *small16;
static void *small32;
static void *large;

static void call(const char *name, UINT message, WPARAM wparam, LPARAM lparam) {
    line(name, (DWORD)SendMessageA(list, message, wparam, lparam));
}

/* 像のリストのどれか。0 は無し、1 から 3 はこのゲストの作った順、他は 4。 */
static void which(const char *name, void *handle) {
    line(name, handle == NULL ? 0u : handle == small16 ? 1u : handle == small32 ? 2u : handle == large ? 3u : 4u);
}

static void set(const char *name, int kind, void *images) {
    which(name, (void *)SendMessageA(list, LVM_SETIMAGELIST, (WPARAM)kind, (LPARAM)images));
}

static void rows(const char *name) {
    static const int codes[4] = {0, 1, 2, 3};
    int row;
    int code;
    put(name);
    put(":\r\n");
    for (row = 0; row < 2; row++) {
        for (code = 0; code < 4; code++) {
            int rect[4] = {0, 0, 0, 0};
            rect[0] = codes[code];
            put("  rect");
            put(" ");
            put_hex((DWORD)SendMessageA(list, LVM_GETITEMRECT, (WPARAM)row, (LPARAM)rect));
            put(" ");
            put_hex((DWORD)rect[0]);
            put(" ");
            put_hex((DWORD)rect[1]);
            put(" ");
            put_hex((DWORD)rect[2]);
            put(" ");
            put_hex((DWORD)rect[3]);
            put("\r\n");
        }
    }
    call("  page", LVM_GETCOUNTPERPAGE, 0, 0);
    call("  top", LVM_GETTOPINDEX, 0, 0);
}

/* 行の上の点ごとに、項目と当たりの旗を書く。 */
static void hits(const char *name) {
    static const int xs[7] = {1, 3, 17, 19, 36, 60, 150};
    int at;
    put(name);
    put(":\r\n");
    for (at = 0; at < 7; at++) {
        int info[5] = {0, 30, 0, 0, 0};
        info[0] = xs[at];
        line("  item", (DWORD)SendMessageA(list, LVM_HITTEST, 0, (LPARAM)info));
        line("  flags", (DWORD)info[2]);
    }
}

static void *images_of(int size) {
    void *images = ImageList_Create(size, size, 0x20u, 1, 1);
    ImageList_AddMasked(images, CreateBitmap(size, size, 1, 1, NULL), 0);
    return images;
}

static void fill(HWND parent, DWORD style) {
    static char name[] = "name";
    Column column = {7, 0, 100, "c", 0, 0};
    Item item = {1, 0, 0, 0, 0, NULL, 0, 0, 0};
    int row;
    list = CreateWindowExA(0, "SysListView32", "", style, 0, 0, 200, 110, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    line("created", (DWORD)(list != NULL));
    SendMessageA(list, LVM_INSERTCOLUMNA, 0, (LPARAM)&column);
    for (row = 0; row < 2; row++) {
        item.item = row;
        item.text = name;
        SendMessageA(list, LVM_INSERTITEMA, 0, (LPARAM)&item);
    }
}

static void counts(const char *name) {
    put(name);
    put(":\r\n");
    line("  small16", (DWORD)ImageList_GetImageCount(small16));
    line("  small32", (DWORD)ImageList_GetImageCount(small32));
    line("  large", (DWORD)ImageList_GetImageCount(large));
}

/* どの呼び出しで行が見出しの下へ下がるか。 */
static void probe(HWND parent) {
    DWORD style = WS_CHILD | LVS_REPORT | LVS_SHAREIMAGELISTS;
    put("== probe\r\n");
    small16 = images_of(16);
    fill(parent, style);
    rows("untouched");
    call("ex.get", LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0);
    rows("after.get");
    call("ex.zero", LVM_SETEXTENDEDLISTVIEWSTYLE, 0, 0);
    rows("after.zero");
    call("ex.full", LVM_SETEXTENDEDLISTVIEWSTYLE, 0, 0x20);
    rows("after.full");
    call("ex.drag", LVM_SETEXTENDEDLISTVIEWSTYLE, 0, 0x10);
    rows("after.drag");
    DestroyWindow(list);
    fill(parent, style);
    set("set.small16", 1, small16);
    rows("image.only");
    DestroyWindow(list);
    fill(parent, style);
    call("ex.drag.only", LVM_SETEXTENDEDLISTVIEWSTYLE, 0, 0x10);
    rows("drag.only");
    DestroyWindow(list);
}

static void scenario(const char *name, HWND parent, DWORD style) {
    put("== ");
    put(name);
    put("\r\n");
    small16 = images_of(16);
    small32 = images_of(32);
    large = images_of(48);
    counts("before");
    fill(parent, style);
    call("ex.first", LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0);
    call("ex.set", LVM_SETEXTENDEDLISTVIEWSTYLE, 0, 0x10);
    call("ex.now", LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0);
    call("ex.masked", LVM_SETEXTENDEDLISTVIEWSTYLE, 0x20, 0x21);
    call("ex.now", LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0);
    call("ex.clear", LVM_SETEXTENDEDLISTVIEWSTYLE, 0x10, 0);
    call("ex.now", LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0);
    call("ex.reset", LVM_SETEXTENDEDLISTVIEWSTYLE, 0, 0);
    which("get.small.first", (void *)SendMessageA(list, LVM_GETIMAGELIST, 1, 0));
    which("get.large.first", (void *)SendMessageA(list, LVM_GETIMAGELIST, 0, 0));
    rows("plain");
    hits("hits.plain");
    set("set.small16", 1, small16);
    set("set.large", 0, large);
    which("get.small", (void *)SendMessageA(list, LVM_GETIMAGELIST, 1, 0));
    which("get.large", (void *)SendMessageA(list, LVM_GETIMAGELIST, 0, 0));
    rows("with16");
    hits("hits.with16");
    set("set.small32", 1, small32);
    rows("with32");
    set("set.small.none", 1, NULL);
    rows("without");
    set("set.small16.again", 1, small16);
    rows("shrunk");
    hits("hits.shrunk");
    call("ex.rows", LVM_SETEXTENDEDLISTVIEWSTYLE, 0, 0x31);
    rows("fullrow");
    hits("hits.fullrow");
    call("ex.reset", LVM_SETEXTENDEDLISTVIEWSTYLE, 0, 0);
    line("destroy", (DWORD)DestroyWindow(list));
    counts("after");
}

void entry(void) {
    static const DWORD init[2] = {8, 1};
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listimages: start\r\n");
    line("init", (DWORD)InitCommonControlsEx(init));
    {
        static WNDCLASSA wc;
        wc.proc = DefWindowProcA;
        wc.instance = GetModuleHandleA(NULL);
        wc.class_name = "SakeImagesParent";
        RegisterClassA(&wc);
    }
    parent = CreateWindowExA(0, "SakeImagesParent", "parent", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    probe(parent);
    scenario("shared", parent, WS_CHILD | LVS_REPORT | LVS_SHAREIMAGELISTS);
    scenario("owned", parent, WS_CHILD | LVS_REPORT);
    put("listimages: end\r\n");
    ExitProcess(42);
}
