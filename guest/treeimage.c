/*
 * 画像の一覧を付けた SysTreeView32 の寸法、当たり、画素を問うゲスト。16 画素の一覧 (赤・青・緑の四角で、左の半分は透ける) と
 * 20 画素の一覧を使う。画素の書き方は guest/treepixels.h。
 */
#include "treepixels.h"

IMPORT HANDLE WINAPI ImageList_Create(int width, int height, UINT flags, int initial, int grow);
IMPORT int WINAPI ImageList_AddMasked(HANDLE list, HBITMAP image, COLORREF mask);
IMPORT BOOL WINAPI ImageList_Destroy(HANDLE list);

#define TVM_GETITEMRECT 0x1104u
#define TVM_SETIMAGELIST 0x1109u
#define TVM_GETIMAGELIST 0x1108u
#define TVM_HITTEST 0x1111u
#define TVM_GETITEMHEIGHT 0x111Cu
#define TVM_GETINDENT 0x1106u
#define TVM_SETITEMA 0x110Du

typedef struct {
    POINT point;
    UINT flags;
    HANDLE item;
} Hit;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static HANDLE list_of(int side) {
    static const DWORD colours[3] = {0xC00000u, 0x0000C0u, 0x008000u};
    HANDLE list = ImageList_Create(side, side, 0x0021u, 3, 0);
    int at;
    for (at = 0; at < 3; at++) {
        BITMAPINFOHEADER header = {0};
        LPVOID bits = NULL;
        HBITMAP image;
        DWORD *out_bits;
        int x;
        int y;
        header.size = sizeof header;
        header.width = side;
        header.height = -side;
        header.planes = 1;
        header.bit_count = 32;
        image = CreateDIBSection(NULL, &header, 0, &bits, NULL, 0);
        out_bits = (DWORD *)bits;
        for (y = 0; y < side; y++) {
            for (x = 0; x < side; x++) {
                out_bits[y * side + x] = x < side / 2 && y >= side / 2 ? 0xFF00FFu : colours[at];
            }
        }
        ImageList_AddMasked(list, image, 0xFF00FFu);
        DeleteObject(image);
    }
    return list;
}

static void picture(int item, int image, int selected) {
    Item got = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    got.mask = 0x0022u;
    got.item = items[item];
    got.image = image;
    got.selected_image = selected;
    SendMessageA(tree, TVM_SETITEMA, 0, (LPARAM)&got);
}

static void measure(void) {
    int at;
    line("  height", (DWORD)SendMessageA(tree, TVM_GETITEMHEIGHT, 0, 0));
    line("  indent", (DWORD)SendMessageA(tree, TVM_GETINDENT, 0, 0));
    for (at = 1; at <= 4; at++) {
        union {
            HANDLE item;
            RECT rect;
        } into;
        into.item = items[at];
        put("  rect");
        field("item", (DWORD)at);
        if (SendMessageA(tree, TVM_GETITEMRECT, TRUE, (LPARAM)&into.rect)) {
            field("left", (DWORD)into.rect.left);
            field("top", (DWORD)into.rect.top);
            field("right", (DWORD)into.rect.right);
            field("bottom", (DWORD)into.rect.bottom);
        }
        put("\r\n");
    }
}

static void hits(int row) {
    int x;
    UINT was = 0xFFFFFFFFu;
    put("  hits");
    for (x = 0; x < WIDTH; x++) {
        Hit hit = {{0, 0}, 0, NULL};
        hit.point.x = x;
        hit.point.y = row;
        SendMessageA(tree, TVM_HITTEST, 0, (LPARAM)&hit);
        if (hit.flags != was) {
            field("x", (DWORD)x);
            field("flags", hit.flags);
            was = hit.flags;
        }
    }
    put("\r\n");
}

static void scene(const char *name) {
    put("== ");
    put(name);
    put("\r\n");
    measure();
    clear();
    line("  answer", (DWORD)SendMessageA(tree, 0x0318u, (WPARAM)memory, 4));
    dump();
}

static void styled(HWND parent, const char *name, DWORD style, HANDLE list) {
    create(parent, style, WIDTH, HEIGHT);
    fill();
    put("== ");
    put(name);
    put(".set\r\n");
    line("  previous", SendMessageA(tree, TVM_SETIMAGELIST, 0, (LPARAM)list) != 0);
    line("  same", (HANDLE)SendMessageA(tree, TVM_GETIMAGELIST, 0, 0) == list);
    expand(1);
    picture(1, 0, 1);
    picture(4, 1, 2);
    picture(5, 2, 0);
    picture(6, 9, 9);
    picture(2, -2, -2);
    select_item(9, 4);
    SetFocus(tree);
    scene(name);
    hits(9);
    hits(27);
    select_item(9, 1);
    scene("moved");
    SetFocus(parent);
    scene("unfocused");
    SendMessageA(tree, TVM_SETIMAGELIST, 0, 0);
    scene("removed");
    DestroyWindow(tree);
}

void entry(void) {
    BITMAPINFOHEADER header = {0};
    LPVOID bits;
    HWND parent;
    HANDLE small;
    HANDLE large;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("treeimage: start\r\n");
    parent = parent_window(proc, 0x00CF0000u);
    header.size = sizeof header;
    header.width = WIDTH;
    header.height = -HEIGHT;
    header.planes = 1;
    header.bit_count = 32;
    memory = CreateCompatibleDC(NULL);
    SelectObject(memory, CreateDIBSection(memory, &header, 0, &bits, NULL, 0));
    pixels = (DWORD *)bits;
    small = list_of(16);
    large = list_of(20);
    styled(parent, "buttons", 0x0001u, small);
    styled(parent, "browse", 0x4001u, small);
    styled(parent, "lines", 0x0007u, small);
    styled(parent, "plain", 0x0000u, small);
    styled(parent, "large", 0x0007u, large);
    ImageList_Destroy(small);
    ImageList_Destroy(large);
    put("treeimage: end\r\n");
    ExitProcess(42);
}
