/*
 * 特権の無いプロセスの CreateSymbolicLinkA・CreateSymbolicLinkW のゲスト。管理者で起こしても同じ答えになるように、初めに
 * SeCreateSymbolicLinkPrivilege をトークンから外す。引数と道筋の誤りが、特権の無いこと (ERROR_PRIVILEGE_NOT_HELD) と
 * どちらが先に出るかと、失敗の後に名前が残らないことを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

typedef struct {
    DWORD count;
    DWORD low;
    DWORD high;
    DWORD attributes;
} TOKEN_PRIVILEGES;

IMPORT BOOL WINAPI OpenProcessToken(HANDLE process, DWORD access, HANDLE *token);
IMPORT BOOL WINAPI AdjustTokenPrivileges(HANDLE token, BOOL disable_all, const TOKEN_PRIVILEGES *wanted, DWORD length,
                                         TOKEN_PRIVILEGES *previous, DWORD *written);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT unsigned char WINAPI CreateSymbolicLinkA(LPCSTR name, LPCSTR target, DWORD flags);
IMPORT unsigned char WINAPI CreateSymbolicLinkW(const WCHAR *name, const WCHAR *target, DWORD flags);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);

#define MARK 1234u
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))
#define SYMBOLIC_LINK_PRIVILEGE 35u
#define REMOVED 4u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void tried(const char *name, const char *target, DWORD flags) {
    DWORD result, error;
    SetLastError(MARK);
    result = CreateSymbolicLinkA(name, target, flags);
    error = GetLastError();
    put("[");
    put(name == NULL ? "(null)" : name);
    put("] [");
    put(target == NULL ? "(null)" : target);
    put("]");
    put_value(" flags", flags);
    put_value(" result", result);
    put_value(" error", error);
    if (name != NULL) {
        put_value(" attributes", GetFileAttributesA(name));
    }
    put("\r\n");
}

void entry(void) {
    static const char *const PAIRS[][2] = {
        {"sl\\new", "file"},       {"sl\\new", "none"},      {"sl\\file", "file"},   {"sl\\dir", "file"},   {"sl\\none\\new", "file"},
        {"sl\\file\\new", "file"}, {"", "file"},             {"sl\\new", ""},        {"sl\\new\\", "file"}, {"sl\\n*w", "file"},
        {"sl\\new", "sl\\n*w"},    {"sl\\new", "Z:\\none"},  {"sl", "file"},
    };
    static const DWORD FLAGS[] = {0, 1, 8};
    static const WCHAR WIDE_NAME[] = {'s', 'l', '\\', 'w', 'i', 'd', 'e', 0};
    static const WCHAR WIDE_TARGET[] = {'f', 'i', 'l', 'e', 0};
    TOKEN_PRIVILEGES removal = {1, SYMBOLIC_LINK_PRIVILEGE, 0, REMOVED};
    HANDLE token;
    HANDLE file;
    DWORD i, j, result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("symlink: start\r\n");
    OpenProcessToken(GetCurrentProcess(), 0x28, &token);
    AdjustTokenPrivileges(token, FALSE, &removal, 0, NULL, NULL);
    CloseHandle(token);
    CreateDirectoryA("sl", NULL);
    CreateDirectoryA("sl\\dir", NULL);
    file = CreateFileA("sl\\file", 0x40000000u, 0, NULL, CREATE_ALWAYS, 0x80, NULL);
    CloseHandle(file);
    for (j = 0; j < COUNT(FLAGS); j++) {
        for (i = 0; i < COUNT(PAIRS); i++) {
            tried(PAIRS[i][0], PAIRS[i][1], FLAGS[j]);
        }
    }
    tried(NULL, "file", 0);
    tried("sl\\new", NULL, 0);
    SetLastError(MARK);
    result = CreateSymbolicLinkW(WIDE_NAME, WIDE_TARGET, 0);
    put_value("wide result", result);
    put_value(" error", GetLastError());
    put("\r\n");
    DeleteFileA("sl\\file");
    RemoveDirectoryA("sl\\dir");
    put_value("clean", (DWORD)RemoveDirectoryA("sl"));
    put("\r\nsymlink: end\r\n");
    ExitProcess(42);
}
