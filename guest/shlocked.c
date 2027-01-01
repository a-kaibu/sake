/*
 * SHFileOperationA の、開いているファイルなど操作の断られる場面の戻り値と、残るファイル。
 *
 * C: の根に sfo.d を作り、窓を出さない旗 (SILENT・NOCONFIRMATION・NOERRORUI・NOCONFIRMMKDIR) で呼ぶ。戻り値と
 * fAnyOperationsAborted と、呼んだ後に在る名前を書く。道筋は書かない。
 */
#include "out.h"

/* shellapi.h は 32 ビットだけ詰めて並べる。 */
#ifndef _WIN64
#pragma pack(push, 1)
#endif
typedef struct {
    HANDLE window;
    DWORD function;
    const void *from;
    const void *to;
    unsigned short flags;
    BOOL aborted;
    LPVOID mappings;
    const void *title;
} OPERATION;
#ifndef _WIN64
#pragma pack(pop)
#endif

IMPORT int WINAPI SHFileOperationA(OPERATION *operation);
IMPORT BOOL WINAPI CreateDirectoryA(LPCSTR name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI SetFileAttributesA(LPCSTR name, DWORD attributes);

#define QUIET (0x4u | 0x10u | 0x400u | 0x200u)
#define MOVE 1u
#define COPY 2u
#define DELETE 3u
#define RENAME 4u

static const char *const WATCHED[] = {"a", "b", "c", "d", "dir", "dir\\f", "dir\\g", "dir\\a", "dir\\b", "x\\f", "x\\g", "x", "y\\f", "y\\g", "y"};

static void make(const char *name) {
    DWORD done;
    HANDLE file = CreateFileA(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    WriteFile(file, "sake", 4, &done, NULL);
    CloseHandle(file);
}

/* 名前を開く (share は FILE_SHARE_*)。 */
static HANDLE hold(const char *name, DWORD share) {
    return CreateFileA(name, 0x80000000u, share, NULL, 3, 0x80, NULL);
}

static void fresh(void) {
    DWORD i;
    for (i = 0; i < sizeof WATCHED / sizeof *WATCHED; i++) {
        SetFileAttributesA(WATCHED[i], 0x80);
        DeleteFileA(WATCHED[i]);
    }
    RemoveDirectoryA("dir");
    RemoveDirectoryA("x");
    RemoveDirectoryA("y");
    make("a");
    make("b");
    CreateDirectoryA("dir", NULL);
    make("dir\\f");
    make("dir\\g");
}

static void report(const char *name, int result, BOOL aborted) {
    DWORD i;
    put(name);
    put("=");
    put_hex((DWORD)result);
    put(" aborted=");
    put_hex((DWORD)aborted);
    put(" left=");
    for (i = 0; i < sizeof WATCHED / sizeof *WATCHED; i++) {
        if (GetFileAttributesA(WATCHED[i]) != 0xFFFFFFFFu) {
            put("[");
            put(WATCHED[i]);
            put("]");
        }
    }
    put("\r\n");
}

static void run(const char *name, DWORD function, const char *from, const char *to, DWORD flags) {
    OPERATION op = {0};
    int result;
    op.function = function;
    op.from = from;
    op.to = to;
    op.flags = (unsigned short)flags;
    result = SHFileOperationA(&op);
    report(name, result, op.aborted);
}

void entry(void) {
    HANDLE held;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shlocked: start\r\n");
    SetCurrentDirectoryA("C:\\");
    CreateDirectoryA("sfo.d", NULL);
    SetCurrentDirectoryA("sfo.d");

    fresh();
    held = hold("a", 0);
    run("delete held", DELETE, "a\0", NULL, QUIET);
    CloseHandle(held);

    fresh();
    held = hold("a", 1);
    run("delete shared read", DELETE, "a\0", NULL, QUIET);
    CloseHandle(held);

    fresh();
    held = hold("a", 0);
    run("delete held then free", DELETE, "a\0b\0", NULL, QUIET);
    CloseHandle(held);

    fresh();
    held = hold("b", 0);
    run("delete free then held", DELETE, "a\0b\0", NULL, QUIET);
    CloseHandle(held);

    fresh();
    held = hold("dir\\f", 0);
    run("delete directory with held", DELETE, "dir\0", NULL, QUIET);
    CloseHandle(held);

    fresh();
    held = hold("dir\\g", 0);
    run("delete directory with held last", DELETE, "dir\0", NULL, QUIET);
    CloseHandle(held);

    fresh();
    held = hold("b", 0);
    run("copy two with held second", COPY, "a\0b\0", "dir\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("dir\\f", 0);
    run("copy directory with held", COPY, "dir\0", "y\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("a", 0);
    run("copy held", COPY, "a\0", "c\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("a", 1);
    run("copy shared read", COPY, "a\0", "c\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("b", 0);
    run("copy onto held", COPY, "a\0", "b\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("a", 0);
    run("move held", MOVE, "a\0", "c\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("b", 0);
    run("move onto held", MOVE, "a\0", "b\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("b", 0);
    run("rename onto held", RENAME, "a\0", "b\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("a", 0);
    run("rename held", RENAME, "a\0", "c\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("dir\\f", 0);
    run("rename directory with held", RENAME, "dir\0", "x\0", QUIET);
    CloseHandle(held);

    fresh();
    held = hold("dir\\f", 0);
    run("move directory with held", MOVE, "dir\0", "x\0", QUIET);
    CloseHandle(held);

    fresh();
    SetCurrentDirectoryA("dir");
    {
        OPERATION op = {0};
        int result;
        op.function = DELETE;
        op.from = "C:\\sfo.d\\dir\0";
        op.flags = (unsigned short)QUIET;
        result = SHFileOperationA(&op);
        SetCurrentDirectoryA("C:\\sfo.d");
        report("delete current directory", result, op.aborted);
    }

    fresh();
    SetCurrentDirectoryA("dir");
    {
        OPERATION op = {0};
        int result;
        op.function = RENAME;
        op.from = "C:\\sfo.d\\dir\0";
        op.to = "C:\\sfo.d\\x\0";
        op.flags = (unsigned short)QUIET;
        result = SHFileOperationA(&op);
        SetCurrentDirectoryA("C:\\sfo.d");
        report("rename current directory", result, op.aborted);
    }

    fresh();
    SetFileAttributesA("a", 1);
    run("delete read only", DELETE, "a\0", NULL, QUIET);

    fresh();
    SetCurrentDirectoryA("C:\\sfo.d");
    SetFileAttributesA("a", 0x80);
    fresh();
    {
        DWORD i;
        for (i = 0; i < sizeof WATCHED / sizeof *WATCHED; i++) {
            DeleteFileA(WATCHED[i]);
        }
    }
    RemoveDirectoryA("dir");
    RemoveDirectoryA("x");
    SetCurrentDirectoryA("C:\\");
    RemoveDirectoryA("sfo.d");
    put("shlocked: done\r\n");
    ExitProcess(42);
}
