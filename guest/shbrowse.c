/*
 * SHBrowseForFolderA の窓の形、木の中身、コールバックの順を測るゲスト。
 *
 * C:\sakebr の下に one, two\deep, empty, file.txt を作り、そこを根にした場合と根を省いた場合を開く。
 * タイマーの中で窓と子の窓と木を読み、指定の操作の後に閉じる。
 */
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
static int scenario;
static int ticks;

static void text_of(const char *name, const char *value) {
    put(" ");
    put(name);
    put("=[");
    put(value);
    put("]");
}

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static HWND find_tree(HWND at) {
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

static void window(HWND hwnd, HWND base, int depth) {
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

static void children(HWND hwnd, int depth) {
    HWND child = GetWindow(hwnd, 5);
    while (child != NULL) {
        window(child, dialog, depth);
        if (depth < 2) {
            children(child, depth + 1);
        }
        child = GetWindow(child, 2);
    }
}

static HANDLE next(HWND tree, UINT which, HANDLE from) {
    return (HANDLE)SendMessageA(tree, TVM_GETNEXTITEM, which, (LPARAM)from);
}

static void items(HWND tree, HANDLE item, HANDLE caret, int depth) {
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

static void dump(void) {
    HWND tree;
    RECT client;
    window(dialog, dialog, 0);
    GetClientRect(dialog, &client);
    line("client.w", (DWORD)client.right);
    line("client.h", (DWORD)client.bottom);
    children(dialog, 1);
    tree = find_tree(dialog);
    if (tree != NULL) {
        items(tree, next(tree, 0, NULL), next(tree, 9, NULL), 0);
    }
}

static int WINAPI callback(HWND hwnd, UINT msg, LPARAM lparam, LPARAM param) {
    put("callback");
    number("msg", msg);
    number("param", (DWORD)param);
    if (msg == 2) {
        char path[260];
        BOOL ok;
        path[0] = 0;
        ok = SHGetPathFromIDListA((const void *)lparam, path);
        number("path_ok", ok != 0);
        text_of("path", path);
    } else if (msg == 3) {
        text_of("name", (const char *)lparam);
    } else {
        number("lparam", (DWORD)lparam);
    }
    put("\r\n");
    if (msg == 1) {
        dialog = hwnd;
    }
    return 0;
}

static void WINAPI tick(HWND hwnd, UINT msg, UINT id, DWORD time) {
    HWND shown = dialog;
    (void)hwnd;
    (void)msg;
    (void)time;
    if (shown == NULL) {
        return;
    }
    ticks++;
    if (ticks == 1) {
        put("-- opened\r\n");
        dump();
        if (scenario == 1) {
            put("-- select two\r\n");
            line("sel", (DWORD)SendMessageA(shown, BFFM_SETSELECTIONA, 1, (LPARAM) "C:\\sakebr\\two\\deep"));
        }
        return;
    }
    if (ticks == 2) {
        if (scenario == 1) {
            dump();
            put("-- ok off, text\r\n");
            line("enable", (DWORD)SendMessageA(shown, BFFM_ENABLEOK, 0, 0));
            line("status", (DWORD)SendMessageA(shown, BFFM_SETSTATUSTEXTA, 0, (LPARAM) "status line"));
            line("oktext", (DWORD)SendMessageA(shown, BFFM_SETOKTEXT, 0, (LPARAM)L"Pick"));
            dump();
            line("enable", (DWORD)SendMessageA(shown, BFFM_ENABLEOK, 0, 1));
        }
        return;
    }
    KillTimer(NULL, id);
    PostMessageA(shown, WM_COMMAND, scenario == 2 ? 2 : 1, 0);
}

static void run(const char *label, const void *root, UINT flags, int how) {
    BrowseInfo info = {0, 0, 0, 0, 0, 0, 0, 0};
    char display[260];
    char path[260];
    void *got;
    UINT timer;
    put("== ");
    put(label);
    number("flags", flags);
    put("\r\n");
    display[0] = 0;
    info.root = root;
    info.display = display;
    info.title = "pick a folder";
    info.flags = flags;
    info.callback = callback;
    info.param = 0x1234;
    info.image = -7;
    dialog = NULL;
    ticks = 0;
    scenario = how;
    timer = SetTimer(NULL, 0, 700, tick);
    line("timer", timer != 0);
    SetLastError(0x5151u);
    got = SHBrowseForFolderA(&info);
    line("last_error", GetLastError());
    put("result");
    number("got", got != NULL);
    number("image", (DWORD)info.image);
    text_of("display", display);
    put("\r\n");
    if (got != NULL) {
        BOOL ok;
        path[0] = 0;
        ok = SHGetPathFromIDListA(got, path);
        put("chosen");
        number("ok", ok != 0);
        text_of("path", path);
        put("\r\n");
        CoTaskMemFree(got);
    }
}

void entry(void) {
    void *root = NULL;
    void *missing = NULL;
    DWORD written_flags = 0;
    HANDLE file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA("C:\\sakebr", NULL);
    CreateDirectoryA("C:\\sakebr\\two", NULL);
    CreateDirectoryA("C:\\sakebr\\two\\deep", NULL);
    CreateDirectoryA("C:\\sakebr\\one", NULL);
    CreateDirectoryA("C:\\sakebr\\empty", NULL);
    file = CreateFileA("C:\\sakebr\\file.txt", 0x40000000u, 0, NULL, 2, 0x80u, NULL);
    CloseHandle(file);
    line("ole", (DWORD)OleInitialize(NULL));
    line("parse", (DWORD)SHParseDisplayName(L"C:\\sakebr", NULL, &root, 0, &written_flags));
    line("parse_missing", (DWORD)SHParseDisplayName(L"C:\\sakebr\\none", NULL, &missing, 0, &written_flags));
    run("rooted", root, 0x0001u, 1);
    run("rooted files", root, 0x4000u, 0);
    run("rooted cancel", root, 0x0004u, 2);
    run("desktop", NULL, 0x0001u, 0);
    run("rooted new", root, 0x0040u, 0);
    run("rooted edit", root, 0x0050u, 0);
    CoTaskMemFree(root);
    DeleteFileA("C:\\sakebr\\file.txt");
    RemoveDirectoryA("C:\\sakebr\\two\\deep");
    RemoveDirectoryA("C:\\sakebr\\two");
    RemoveDirectoryA("C:\\sakebr\\one");
    RemoveDirectoryA("C:\\sakebr\\empty");
    RemoveDirectoryA("C:\\sakebr");
    ExitProcess(42);
}
