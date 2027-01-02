/*
 * guest/shbrowse.c が使う SHBrowseForFolderA の宣言と、開いた窓を書き出す手続き。
 */
#ifndef SAKE_GUEST_SHBROWSE_H
#define SAKE_GUEST_SHBROWSE_H

#include "out.h"
#include "user.h"

typedef struct {
    HWND owner;
    const void *root;
    char *display;
    const char *title;
    UINT flags;
    int(WINAPI *callback)(HWND, UINT, LPARAM, LPARAM);
    LPARAM param;
    int image;
} BrowseInfo;

typedef struct {
    UINT mask;
    HANDLE item;
    UINT state;
    UINT state_mask;
    char *text;
    int text_max;
    int image;
    int selected_image;
    int children;
    LPARAM param;
} Item;

IMPORT void *WINAPI SHBrowseForFolderA(BrowseInfo *info);
IMPORT void *WINAPI SHBrowseForFolderW(BrowseInfo *info);
IMPORT BOOL WINAPI SHGetPathFromIDListA(const void *list, char *path);
IMPORT int WINAPI SHParseDisplayName(const unsigned short *name, void *bind, void **list, DWORD in, DWORD *out_flags);
IMPORT void WINAPI CoTaskMemFree(void *memory);
IMPORT int WINAPI OleInitialize(void *reserved);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int max);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI MapWindowPoints(HWND from, HWND to, POINT *points, UINT count);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);

#define WM_COMMAND 0x0111u
#define TVM_GETNEXTITEM 0x110Au
#define TVM_GETITEMA 0x110Cu
#define BFFM_SETSELECTIONA 0x0466u
#define BFFM_ENABLEOK 0x0465u
#define BFFM_SETSTATUSTEXTA 0x0464u
#define BFFM_SETOKTEXT 0x0469u

static HWND dialog;

static inline void text_of(const char *name, const char *value) {
    put(" ");
    put(name);
    put("=[");
    put(value);
    put("]");
}

static inline void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static inline HWND find_tree(HWND at) {
    HWND child = GetWindow(at, 5);
    while (child != NULL) {
        char name[64];
        HWND found;
        name[0] = 0;
        GetClassNameA(child, name, 64);
        if (name[0] == 'S' && name[1] == 'y' && name[2] == 's' && name[3] == 'T') {
            return child;
        }
        found = find_tree(child);
        if (found != NULL) {
            return found;
        }
        child = GetWindow(child, 2);
    }
    return NULL;
}

static inline void window(HWND hwnd, HWND base, int depth) {
    char name[64];
    char text[260];
    RECT rect;
    POINT corner;
    int at;
    name[0] = 0;
    text[0] = 0;
    GetClassNameA(hwnd, name, 64);
    GetWindowTextA(hwnd, text, 260);
    GetWindowRect(hwnd, &rect);
    corner.x = rect.left;
    corner.y = rect.top;
    MapWindowPoints(NULL, base, &corner, 1);
    for (at = 0; at < depth; at++) {
        put("  ");
    }
    put("window");
    text_of("class", name);
    number("id", (DWORD)GetDlgCtrlID(hwnd));
    number("style", (DWORD)GetWindowLongA(hwnd, -16));
    number("ex", (DWORD)GetWindowLongA(hwnd, -20));
    number("x", (DWORD)corner.x);
    number("y", (DWORD)corner.y);
    number("w", (DWORD)(rect.right - rect.left));
    number("h", (DWORD)(rect.bottom - rect.top));
    text_of("text", text);
    put("\r\n");
}

static inline void children(HWND hwnd, int depth) {
    HWND child = GetWindow(hwnd, 5);
    while (child != NULL) {
        window(child, dialog, depth);
        if (depth < 2) {
            children(child, depth + 1);
        }
        child = GetWindow(child, 2);
    }
}

static inline HANDLE next(HWND tree, UINT which, HANDLE from) {
    return (HANDLE)SendMessageA(tree, TVM_GETNEXTITEM, which, (LPARAM)from);
}

static inline void items(HWND tree, HANDLE item, HANDLE caret, int depth) {
    int shown = 0;
    while (item != NULL && shown < 24) {
        Item got = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
        char text[260];
        int at;
        text[0] = 0;
        got.mask = 0x001Bu | 0x0040u | 0x0020u;
        got.item = item;
        got.state_mask = 0xFFFFu;
        got.text = text;
        got.text_max = 260;
        SendMessageA(tree, TVM_GETITEMA, 0, (LPARAM)&got);
        for (at = 0; at < depth; at++) {
            put("  ");
        }
        put("item");
        text_of("text", got.text);
        number("state", got.state);
        number("children", (DWORD)got.children);
        number("image", (DWORD)got.image);
        number("selected", (DWORD)got.selected_image);
        number("caret", item == caret);
        put("\r\n");
        if (depth < 3) {
            items(tree, next(tree, 4, item), caret, depth + 1);
        }
        item = next(tree, 1, item);
        shown++;
    }
}

static inline void dump(void) {
    HWND tree;
    RECT client;
    window(dialog, dialog, 0);
    GetClientRect(dialog, &client);
    line("client.w", (DWORD)client.right);
    line("client.h", (DWORD)client.bottom);
    children(dialog, 1);
    tree = find_tree(dialog);
    if (tree != NULL) {
        line("tree.item_height", (DWORD)SendMessageA(tree, 0x111Cu, 0, 0));
        line("tree.indent", (DWORD)SendMessageA(tree, 0x1106u, 0, 0));
        line("tree.dialog_font", SendMessageA(tree, 0x31u, 0, 0) == SendMessageA(dialog, 0x31u, 0, 0));
        items(tree, next(tree, 0, NULL), next(tree, 9, NULL), 0);
    }
}

#endif
