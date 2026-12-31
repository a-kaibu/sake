/*
 * SHBrowseForFolderA の窓の形、木の中身、コールバックの順を測るゲスト。
 *
 * C:\sakebr の下に one, two\deep, empty, file.txt を作り、そこを根にした場合と根を省いた場合を開く。
 * タイマーの中で窓と子の窓と木を読み、指定の操作の後に閉じる。
 */
#include "shbrowse.h"

static int scenario;
static int ticks;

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
