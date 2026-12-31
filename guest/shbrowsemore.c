/*
 * SHBrowseForFolderA の並びの順、隠した項目、開く操作と選ぶ操作の知らせ、BFFM の指定、持ち主、閉じるキーを測るゲスト。
 *
 * C:\sakebm の下に名前の順を見分ける項目を作り、そこを根にして開く。
 */
#include "shbrowse.h"

IMPORT BOOL WINAPI SetFileAttributesA(const char *name, DWORD attributes);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);

#define TVM_EXPAND 0x1102u
#define TVM_SELECTITEM 0x110Bu
#define BFFM_SETEXPANDED 0x046Au
#define WM_KEYDOWN 0x0100u
#define WM_CLOSE 0x0010u

static int scenario;
static int ticks;
static HWND owner;
static void *root;

static int WINAPI callback(HWND hwnd, UINT msg, LPARAM lparam, LPARAM param) {
    (void)param;
    put("callback");
    number("msg", msg);
    if (msg == 2) {
        char path[260];
        BOOL ok;
        path[0] = 0;
        ok = SHGetPathFromIDListA((const void *)lparam, path);
        number("path_ok", ok != 0);
        text_of("path", path);
    }
    put("\r\n");
    if (msg == 1) {
        dialog = hwnd;
    }
    return 0;
}

static HANDLE child_named(HWND tree, HANDLE parent, char first) {
    HANDLE item = next(tree, 4, parent);
    while (item != NULL) {
        Item got = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
        char text[260];
        text[0] = 0;
        got.mask = 0x0001u;
        got.item = item;
        got.text = text;
        got.text_max = 260;
        SendMessageA(tree, TVM_GETITEMA, 0, (LPARAM)&got);
        if (got.text[0] == first) {
            return item;
        }
        item = next(tree, 1, item);
    }
    return NULL;
}

static void state_of_windows(void) {
    put("state");
    number("owner_enabled", owner != NULL && IsWindowEnabled(owner) != 0);
    number("focus_is_tree", GetFocus() == find_tree(dialog));
    number("focus_is_dialog", GetFocus() == dialog);
    put("\r\n");
}

static void WINAPI tick(HWND hwnd, UINT msg, UINT_PTR id, DWORD time) {
    HWND shown = dialog;
    HWND tree;
    HANDLE top;
    (void)hwnd;
    (void)msg;
    (void)time;
    if (shown == NULL) {
        return;
    }
    tree = find_tree(shown);
    top = next(tree, 0, NULL);
    ticks++;
    if (ticks == 1) {
        put("-- opened\r\n");
        state_of_windows();
        if (scenario == 0) {
            items(tree, top, next(tree, 9, NULL), 0);
        } else if (scenario == 1) {
            put("-- expand by message\r\n");
            line("expand", (DWORD)SendMessageA(tree, TVM_EXPAND, 2, (LPARAM)child_named(tree, top, 'b')));
            items(tree, top, next(tree, 9, NULL), 0);
            put("-- select by message\r\n");
            line("select", (DWORD)SendMessageA(tree, TVM_SELECTITEM, 9, (LPARAM)child_named(tree, top, 'A')));
            put("-- collapse root\r\n");
            line("collapse", (DWORD)SendMessageA(tree, TVM_EXPAND, 1, (LPARAM)top));
            items(tree, top, next(tree, 9, NULL), 0);
        } else if (scenario == 2) {
            put("-- expanded by path\r\n");
            line("expanded", (DWORD)SendMessageA(shown, BFFM_SETEXPANDED, 1, (LPARAM)L"C:\\sakebm\\b"));
            items(tree, top, next(tree, 9, NULL), 0);
            put("-- selection by list\r\n");
            line("sel", (DWORD)SendMessageA(shown, BFFM_SETSELECTIONA, 0, (LPARAM)root));
            put("-- selection missing\r\n");
            line("sel", (DWORD)SendMessageA(shown, BFFM_SETSELECTIONA, 1, (LPARAM) "C:\\sakebm\\none"));
            put("-- selection file\r\n");
            line("sel", (DWORD)SendMessageA(shown, BFFM_SETSELECTIONA, 1, (LPARAM) "C:\\sakebm\\z.txt"));
            put("-- selection outside\r\n");
            line("sel", (DWORD)SendMessageA(shown, BFFM_SETSELECTIONA, 1, (LPARAM) "C:\\Windows"));
            items(tree, top, next(tree, 9, NULL), 0);
        }
        return;
    }
    if (ticks == 2) {
        state_of_windows();
        if (scenario == 3) {
            put("-- return key\r\n");
            PostMessageA(tree, WM_KEYDOWN, 0x0D, 0x001C0001);
            return;
        }
        if (scenario == 4) {
            put("-- escape key\r\n");
            PostMessageA(tree, WM_KEYDOWN, 0x1B, 0x00010001);
            return;
        }
        if (scenario == 5) {
            put("-- close\r\n");
            PostMessageA(shown, WM_CLOSE, 0, 0);
            return;
        }
    }
    KillTimer(NULL, id);
    PostMessageA(shown, WM_COMMAND, 1, 0);
}

static void run(const char *label, UINT flags, int how, BOOL named) {
    BrowseInfo info = {0, 0, 0, 0, 0, 0, 0, 0};
    char display[260];
    char path[260];
    void *got;
    put("== ");
    put(label);
    number("flags", flags);
    put("\r\n");
    display[0] = 0;
    info.owner = owner;
    info.root = root;
    info.display = named ? display : NULL;
    info.title = named ? NULL : "title";
    info.flags = flags;
    info.callback = callback;
    dialog = NULL;
    ticks = 0;
    scenario = how;
    SetTimer(NULL, 0, 700, tick);
    got = SHBrowseForFolderA(&info);
    put("result");
    number("got", got != NULL);
    text_of("display", display);
    put("\r\n");
    if (got != NULL) {
        path[0] = 0;
        line("path_ok", SHGetPathFromIDListA(got, path) != 0);
        text_of("path", path);
        put("\r\n");
        CoTaskMemFree(got);
    }
}

static void touch(const char *name, DWORD attributes) {
    HANDLE file = CreateFileA(name, 0x40000000u, 0, NULL, 2, attributes, NULL);
    CloseHandle(file);
}

static const char *const directories[] = {"C:\\sakebm", "C:\\sakebm\\b", "C:\\sakebm\\b\\inner", "C:\\sakebm\\A", "C:\\sakebm\\a10", "C:\\sakebm\\a2", "C:\\sakebm\\_x", "C:\\sakebm\\hidden", "C:\\sakebm\\system", "C:\\sakebm\\dot.dir"};
static const char *const files[] = {"C:\\sakebm\\z.txt", "C:\\sakebm\\c.zip", "C:\\sakebm\\d.exe", "C:\\sakebm\\noext", "C:\\sakebm\\h.txt"};

void entry(void) {
    DWORD written = 0;
    DWORD at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (at = 0; at < sizeof directories / sizeof *directories; at++) {
        CreateDirectoryA(directories[at], NULL);
    }
    for (at = 0; at < sizeof files / sizeof *files; at++) {
        touch(files[at], 0x80u);
    }
    SetFileAttributesA("C:\\sakebm\\hidden", 0x02u);
    SetFileAttributesA("C:\\sakebm\\system", 0x06u);
    SetFileAttributesA("C:\\sakebm\\h.txt", 0x02u);
    line("ole", (DWORD)OleInitialize(NULL));
    line("parse", (DWORD)SHParseDisplayName(L"C:\\sakebm", NULL, &root, 0, &written));
    run("order", 0x4001u, 0, TRUE);
    run("expand and select", 0x0001u, 1, TRUE);
    run("set", 0x0001u, 2, TRUE);
    owner = CreateWindowExA(0, "Static", "owner", 0x10CF0000u, 100, 80, 400, 300, NULL, NULL, GetModuleHandleA(NULL), NULL);
    line("owner", owner != NULL);
    run("return", 0x0001u, 3, TRUE);
    run("escape", 0x0001u, 4, TRUE);
    run("close", 0x0001u, 5, TRUE);
    run("no name", 0x0000u, 6, FALSE);
    CoTaskMemFree(root);
    SetFileAttributesA("C:\\sakebm\\hidden", 0x80u);
    SetFileAttributesA("C:\\sakebm\\system", 0x80u);
    SetFileAttributesA("C:\\sakebm\\h.txt", 0x80u);
    for (at = 0; at < sizeof files / sizeof *files; at++) {
        DeleteFileA(files[at]);
    }
    for (at = sizeof directories / sizeof *directories; at > 0; at--) {
        RemoveDirectoryA(directories[at - 1]);
    }
    ExitProcess(42);
}
