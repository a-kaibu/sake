/*
 * MoveFileExA・W の MOVEFILE_DELAY_UNTIL_REBOOT (7-Zip の Uninstall.exe)。親は、管理者に上げたかによらない旗と名前の
 * 断り方を書く。管理者に上げた子 (ShellExecuteExA の runas) は、予定に足す呼び方の答え・最後のエラー・ファイルが残るかと、
 * 自分の足した PendingFileRenameOperations の文字列 (今のディレクトリは . にする) を書く。管理者でないプロセスの
 * ERROR_ACCESS_DENIED は docs/measured/kernel32.md。
 */
#include "out.h"

typedef struct {
    DWORD size;
    DWORD mask;
    HANDLE hwnd;
    const char *verb;
    const char *file;
    const char *parameters;
    const char *directory;
    int show;
    HANDLE instance;
    void *id_list;
    const char *class_name;
    void *class_key;
    DWORD hot_key;
    HANDLE icon;
    HANDLE process;
} EXECUTEINFO;

IMPORT BOOL WINAPI ShellExecuteExA(EXECUTEINFO *info);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT DWORD WINAPI GetFileAttributesA(const char *name);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);
IMPORT BOOL WINAPI SetCurrentDirectoryA(const char *name);
IMPORT BOOL WINAPI CreateDirectoryA(const char *name, void *security);
IMPORT BOOL WINAPI RemoveDirectoryA(const char *name);
IMPORT BOOL WINAPI DeleteFileA(LPCSTR name);
IMPORT BOOL WINAPI MoveFileExA(const char *from, const char *to, DWORD flags);
IMPORT BOOL WINAPI MoveFileExW(const unsigned short *from, const unsigned short *to, DWORD flags);
IMPORT LONG WINAPI RegOpenKeyExA(HANDLE key, const char *sub, DWORD options, DWORD access, HANDLE *opened);
IMPORT LONG WINAPI RegQueryValueExA(HANDLE key, const char *name, DWORD *reserved, DWORD *type, void *data, DWORD *size);

static char value[65536];
static char exe[260];
static char directory[260];
static const unsigned short wide[] = {'m', 'd', '.', 'f', 'r', 'o', 'm', 0};

static void create(const char *name) {
    CloseHandle(CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL));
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

/* 予定の値を読んで、バイトの数を返す (値が無ければ 0)。 */
static DWORD pending(void) {
    HANDLE key = 0;
    DWORD type = 0, size = sizeof value - 1;
    RegOpenKeyExA((HANDLE)0x80000002u, "SYSTEM\\CurrentControlSet\\Control\\Session Manager", 0, 0x20019, &key);
    if (RegQueryValueExA(key, "PendingFileRenameOperations", NULL, &type, value, &size) != 0) {
        return 0;
    }
    line("type", type);
    return size;
}

static int starts(const char *text, const char *prefix) {
    while (*prefix != 0) {
        char x = *text++, y = *prefix++;
        if (x >= 'a' && x <= 'z') {
            x = (char)(x - 32);
        }
        if (y >= 'a' && y <= 'z') {
            y = (char)(y - 32);
        }
        if (x != y) {
            return 0;
        }
    }
    return 1;
}

/* `from` バイト目からの予定の文字列を一行ずつ書く。今のディレクトリは . にする。 */
static void entries(DWORD from, DWORD size) {
    DWORD at = from;
    while (at + 1 < size) {
        char *text = value + at;
        DWORD length_of = length(text), i = 0;
        while (i < length_of && !starts(text + i, "\\??\\")) {
            i++;
        }
        put("[");
        if (i < length_of && starts(text + i + 4, directory)) {
            text[i + 4] = 0;
            put(text);
            put(".");
            put(text + i + 4 + 1 + length(directory + 1));
        } else {
            put(text);
        }
        put("]\r\n");
        at += length_of + 1;
    }
}

static void child(void) {
    DWORD before, after;
    out = CreateFileA("md.child.txt", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    before = pending();
    attempt("delete", "md.from", NULL, 4, 0);
    attempt("delete missing", "md.none", NULL, 4, 0);
    attempt("delete missing directory", "md.none\\x", NULL, 4, 0);
    attempt("move", "md.from", "md.to", 4, 0);
    attempt("move exists", "md.from", "md.to", 4, 1);
    attempt("replace", "md.from", "md.to", 5, 1);
    attempt("write through", "md.from", NULL, 4 | 8, 0);
    attempt("unknown flag", "md.from", NULL, 4 | 0x100, 0);
    create("md.from");
    SetLastError(0x1234);
    report("delete wide", MoveFileExW(wide, NULL, 4));
    DeleteFileA("md.from");
    CreateDirectoryA("md.dir", NULL);
    attempt("directory", "md.dir", NULL, 4, 0);
    attempt("directory slash", "md.dir\\", NULL, 4, 0);
    attempt("directory to", "md.dir", "md.to", 4, 0);
    attempt("delete replace", "md.from", NULL, 5, 0);
    attempt("dots", ".\\md.dir\\..\\md.from", NULL, 4, 0);
    attempt("missing to missing", "md.none", "md.to", 5, 0);
    attempt("to missing directory", "md.from", "md.none\\x", 4, 0);
    RemoveDirectoryA("md.dir");
    after = pending();
    /* 値の終わりの 0 は、次の文字列を足すと次の文字列の始まりになる。 */
    entries(before == 0 ? 0 : before - 1, after);
    CloseHandle(out);
    ExitProcess(0);
}

static void parent(void) {
    EXECUTEINFO info = {0};
    HANDLE file;
    DWORD got = 0;
    attempt("delete copy allowed", "md.from", NULL, 6, 0);
    attempt("move copy allowed", "md.from", "md.to", 6, 0);
    attempt("hard link", "md.from", "md.to", 4 | 0x10, 0);
    attempt("delete empty", "", NULL, 4, 0);
    attempt("delete null", NULL, NULL, 4, 0);
    attempt("to empty", "md.from", "", 4, 0);
    attempt("null without delay", "md.from", NULL, 0, 0);
    info.size = sizeof info;
    info.mask = 0x800540;
    info.verb = "runas";
    info.file = exe;
    info.parameters = "child";
    info.show = 1;
    line("started", (DWORD)ShellExecuteExA(&info));
    WaitForSingleObject(info.process, 0xFFFFFFFFu);
    CloseHandle(info.process);
    file = CreateFileA("md.child.txt", 0x80000000u, 1, NULL, 3, 0, NULL);
    ReadFile(file, value, sizeof value - 1, &got, NULL);
    CloseHandle(file);
    value[got] = 0;
    put(value);
    DeleteFileA("md.child.txt");
    ExitProcess(42);
}

void entry(void) {
    const char *command = GetCommandLineA();
    DWORD n = GetModuleFileNameA(NULL, exe, sizeof exe);
    DWORD i, end = length(command);
    for (i = 0; i < n; i++) {
        directory[i] = exe[i];
    }
    while (n > 0 && directory[n - 1] != '\\') {
        n--;
    }
    directory[n - 1] = 0;
    SetCurrentDirectoryA(directory);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (end >= 5 && starts(command + end - 5, "child")) {
        child();
    }
    parent();
    ExitProcess(42);
}
