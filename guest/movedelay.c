/*
 * MoveFileExA・W の MOVEFILE_DELAY_UNTIL_REBOOT (7-Zip の Uninstall.exe)。管理者に上げたトークンと、管理者の組を外した
 * トークンで、答え・最後のエラー・ファイルが残るか・予定の値を書く。
 */
#include "out.h"

IMPORT DWORD WINAPI GetFileAttributesA(const char *name);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT BOOL WINAPI CreateDirectoryA(const char *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(const char *name);
IMPORT BOOL WINAPI MoveFileExA(const char *from, const char *to, DWORD flags);
IMPORT BOOL WINAPI MoveFileExW(const unsigned short *from, const unsigned short *to, DWORD flags);
IMPORT BOOL WINAPI CreateRestrictedToken(HANDLE token, DWORD flags, DWORD disable, const void *sids, DWORD remove, const void *privileges, DWORD restrict_count, const void *restricted, HANDLE *made);
IMPORT BOOL WINAPI ImpersonateLoggedOnUser(HANDLE token);
IMPORT BOOL WINAPI RevertToSelf(void);
IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, const char *sub, DWORD options, DWORD access, HANDLE *opened);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, const char *name, DWORD *reserved, DWORD *type, void *data, DWORD *size);

static char value[65536];
static const unsigned short wide[] = {'m', 'd', '.', 'f', 'r', 'o', 'm', 0};

static void create(const char *name) {
    CloseHandle(CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL));
}

static void pending(void) {
    HANDLE key = 0;
    DWORD type = 0, size = sizeof value - 1, i;
    LONG opened = RegOpenKeyExA((HANDLE)0x80000002u, "SYSTEM\\CurrentControlSet\\Control\\Session Manager", 0, 0x20019, &key);
    LONG read;
    line("open", (DWORD)opened);
    read = RegQueryValueExA(key, "PendingFileRenameOperations", NULL, &type, value, &size);
    line("query", (DWORD)read);
    if (read != 0) {
        return;
    }
    line("type", type);
    line("size", size);
    for (i = 0; i < size; i++) {
        if (value[i] == 0) {
            value[i] = '|';
        }
    }
    value[size] = 0;
    put(value);
    put("\r\n");
}

static void report(const char *name, BOOL moved) {
    DWORD error = GetLastError();
    put(name);
    put("\r\n");
    line("moved", (DWORD)moved);
    line("error", error);
    line("from", GetFileAttributesA("md.from") != 0xFFFFFFFFu);
    line("to", GetFileAttributesA("md.to") != 0xFFFFFFFFu);
}

static void attempt(const char *name, const char *from, const char *to, DWORD flags, int target) {
    create("md.from");
    if (target) {
        create("md.to");
    }
    SetLastError(0x1234);
    report(name, MoveFileExA(from, to, flags));
    DeleteFileA("md.from");
    DeleteFileA("md.to");
}

static void second(void) {
    HANDLE key = 0;
    DWORD type = 0, size = sizeof value - 1;
    RegOpenKeyExA((HANDLE)0x80000002u, "SYSTEM\\CurrentControlSet\\Control\\Session Manager", 0, 0x20019, &key);
    line("query second", (DWORD)RegQueryValueExA(key, "PendingFileRenameOperations2", NULL, &type, value, &size));
}

static void all(void) {
    attempt("delete", "md.from", NULL, 4, 0);
    pending();
    attempt("delete missing", "md.none", NULL, 4, 0);
    attempt("delete missing directory", "md.none\\x", NULL, 4, 0);
    attempt("delete empty", "", NULL, 4, 0);
    attempt("delete null", NULL, NULL, 4, 0);
    attempt("move", "md.from", "md.to", 4, 0);
    pending();
    attempt("move exists", "md.from", "md.to", 4, 1);
    attempt("replace", "md.from", "md.to", 5, 1);
    pending();
    attempt("copy allowed", "md.from", "md.to", 6, 0);
    attempt("write through", "md.from", NULL, 4 | 8, 0);
    attempt("unknown flag", "md.from", NULL, 4 | 0x100, 0);
    attempt("to empty", "md.from", "", 4, 0);
    attempt("null without delay", "md.from", NULL, 0, 0);
    create("md.from");
    SetLastError(0x1234);
    report("delete wide", MoveFileExW(wide, NULL, 4));
    DeleteFileA("md.from");
    pending();
    CreateDirectoryA("md.dir", NULL);
    attempt("directory", "md.dir", NULL, 4, 0);
    attempt("directory slash", "md.dir\\", NULL, 4, 0);
    attempt("directory to", "md.dir", "md.to", 4, 0);
    attempt("delete copy allowed", "md.from", NULL, 6, 0);
    attempt("delete replace", "md.from", NULL, 5, 0);
    attempt("dots", ".\\md.dir\\..\\md.from", NULL, 4, 0);
    attempt("missing to missing", "md.none", "md.to", 5, 0);
    attempt("to missing directory", "md.from", "md.none\\x", 4, 0);
    attempt("hard link", "md.from", "md.to", 4 | 0x10, 0);
    pending();
    second();
    RemoveDirectoryA("md.dir");
}

void entry(void) {
    HANDLE token = 0, limited = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("limited\r\n");
    line("token", (DWORD)OpenProcessToken(GetCurrentProcess(), 0xB, &token));
    line("restricted", (DWORD)CreateRestrictedToken(token, 4, 0, NULL, 0, NULL, 0, NULL, &limited));
    line("impersonate", (DWORD)ImpersonateLoggedOnUser(limited));
    all();
    line("revert", (DWORD)RevertToSelf());
    put("elevated\r\n");
    all();
    ExitProcess(42);
}
