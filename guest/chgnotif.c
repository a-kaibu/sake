/*
 * ディレクトリの変化の通知の縦断シナリオ (kernel32 の FindFirstChangeNotificationA・FindNextChangeNotification・
 * FindCloseChangeNotification)。体験版 a3fd は今のディレクトリを FindFirstChangeNotificationA(".", FALSE, 0x19)
 * (FILE_NAME・LAST_WRITE・SIZE の組) で見張る。FindClose(INVALID_HANDLE_VALUE) も呼ぶ。
 *
 * 見張るのはシナリオが作るディレクトリ。待ちの答えは、変化を起こした後は 2 秒まで、起きないことを確かめるときは 200 ms。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef struct {
    DWORD bytes[80];
} FIND_DATA;

IMPORT HANDLE WINAPI FindFirstChangeNotificationA(LPCSTR path, BOOL subtree, DWORD filter);
IMPORT HANDLE WINAPI FindFirstChangeNotificationW(const unsigned short *path, BOOL subtree, DWORD filter);
IMPORT BOOL WINAPI FindNextChangeNotification(HANDLE handle);
IMPORT BOOL WINAPI FindCloseChangeNotification(HANDLE handle);
IMPORT BOOL WINAPI FindClose(HANDLE handle);

#define MARK 1234u
#define DIR "sake_chgnotif"
#define SOON 2000
#define QUIET 200

static HANDLE watch(const char *name, LPCSTR path, BOOL subtree, DWORD filter) {
    HANDLE handle;
    SetLastError(MARK);
    handle = FindFirstChangeNotificationA(path, subtree, filter);
    put(name);
    put("=");
    put_hex(handle != INVALID_HANDLE_VALUE && handle != NULL);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return handle;
}

/* UTF-16 の名前の見張り。`path` は ASCII。 */
static HANDLE watch_wide(const char *name, const char *path, BOOL subtree, DWORD filter) {
    unsigned short wide[64];
    DWORD i = 0;
    HANDLE handle;
    do {
        wide[i] = (unsigned char)path[i];
    } while (path[i++] != 0);
    SetLastError(MARK);
    handle = FindFirstChangeNotificationW(wide, subtree, filter);
    put(name);
    put("=");
    put_hex(handle != INVALID_HANDLE_VALUE && handle != NULL);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    return handle;
}

static void answer(const char *name, BOOL result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void wait(const char *name, HANDLE handle, DWORD time) {
    DWORD result;
    SetLastError(MARK);
    result = WaitForSingleObject(handle, time);
    answer(name, (BOOL)result);
}

static void next(const char *name, HANDLE handle) {
    BOOL result;
    SetLastError(MARK);
    result = FindNextChangeNotification(handle);
    answer(name, result);
}

static void close(const char *name, HANDLE handle) {
    BOOL result;
    SetLastError(MARK);
    result = FindCloseChangeNotification(handle);
    answer(name, result);
}

static HANDLE make(LPCSTR path) {
    return CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, CREATE_ALWAYS, 0, NULL);
}

static void grow(HANDLE file) {
    DWORD written = 0;
    WriteFile(file, "sake", 4, &written, NULL);
}

void entry(void) {
    HANDLE all;
    HANDLE names;
    HANDLE dirs;
    HANDLE deep;
    HANDLE file;
    BOOL result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    result = FindClose(INVALID_HANDLE_VALUE);
    answer("findclose.invalid", result);
    CreateDirectoryA(DIR, NULL);
    CreateDirectoryA(DIR "\\sub", NULL);
    watch("first.missing", "sake_chgnotif_none", FALSE, 0x19);
    watch("first.no_filter", DIR, FALSE, 0);
    watch("first.bad_filter", DIR, FALSE, 0x1000);
    file = make(DIR "\\old");
    CloseHandle(file);
    watch("first.file", DIR "\\old", FALSE, 0x19);
    watch_wide("wide.missing", "sake_chgnotif_none", FALSE, 0x19);
    watch_wide("wide.empty", "", FALSE, 0x19);
    watch_wide("wide.no_filter", DIR, FALSE, 0);
    watch_wide("wide.file", DIR "\\old", FALSE, 0x19);
    all = watch_wide("wide.all", DIR, FALSE, 0x19);
    file = make(DIR "\\wide");
    CloseHandle(file);
    wait("wide.create", all, SOON);
    close("wide.close", all);
    DeleteFileA(DIR "\\wide");
    all = watch("first.all", DIR, FALSE, 0x19);
    names = watch("first.names", DIR, FALSE, 0x1);
    dirs = watch("first.dirs", DIR, FALSE, 0x2);
    deep = watch("first.deep", DIR, TRUE, 0x19);
    wait("quiet.all", all, QUIET);
    /* 名前の作成。 */
    file = make(DIR "\\new");
    wait("create.all", all, SOON);
    wait("create.names", names, SOON);
    wait("create.deep", deep, SOON);
    wait("create.dirs", dirs, QUIET);
    wait("create.all.again", all, 0);
    next("create.all.next", all);
    next("create.names.next", names);
    next("create.deep.next", deep);
    /* 開いたままの書き込みと、閉じたとき。 */
    grow(file);
    CloseHandle(file);
    wait("write.all", all, SOON);
    wait("write.names", names, QUIET);
    /* 合図された後の、次を待つ前の変化は残る。 */
    DeleteFileA(DIR "\\new");
    wait("delete.names", names, SOON);
    next("delete.all.next", all);
    wait("delete.all.kept", all, SOON);
    next("delete.names.next", names);
    wait("delete.names.quiet", names, QUIET);
    /* 下のディレクトリの中。 */
    next("sub.all.next", all);
    wait("sub.all.before", all, QUIET);
    next("sub.deep.next", deep);
    wait("sub.deep.kept", deep, SOON);
    next("sub.deep.next2", deep);
    wait("sub.deep.before", deep, QUIET);
    file = make(DIR "\\sub\\inner");
    CloseHandle(file);
    wait("sub.deep", deep, SOON);
    wait("sub.names", names, QUIET);
    CreateDirectoryA(DIR "\\dir", NULL);
    wait("mkdir.dirs", dirs, SOON);
    wait("mkdir.names", names, QUIET);
    close("close.names", names);
    next("closed.next", names);
    close("closed.close", names);
    SetLastError(MARK);
    result = CloseHandle(dirs);
    answer("closehandle", result);
    close("close.all", all);
    close("close.deep", deep);
    close("close.invalid", INVALID_HANDLE_VALUE);
    next("next.invalid", INVALID_HANDLE_VALUE);
    DeleteFileA(DIR "\\sub\\inner");
    DeleteFileA(DIR "\\old");
    RemoveDirectoryA(DIR "\\sub");
    RemoveDirectoryA(DIR "\\dir");
    line("cleanup", (DWORD)RemoveDirectoryA(DIR));
    put("chgnotif: exit\r\n");
    ExitProcess(42);
}
