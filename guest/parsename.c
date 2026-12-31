/*
 * SHParseDisplayName と ILCreateFromPathW が作る ITEMIDLIST を測るゲスト。
 *
 * 作れる名前と作れない名前の HRESULT、最後のエラー、属性、一覧の項目の数と道筋を書く。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT long WINAPI OleInitialize(void *reserved);
IMPORT void WINAPI OleUninitialize(void);
IMPORT BOOL WINAPI CreateDirectoryW(const WCHAR *path, void *security);
IMPORT HANDLE WINAPI CreateFileW(const WCHAR *path, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE model);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT long WINAPI SHParseDisplayName(const WCHAR *name, void *context, void **list, DWORD mask, DWORD *attributes);
IMPORT void *WINAPI ILCreateFromPathW(const WCHAR *path);
IMPORT void WINAPI ILFree(void *list);
IMPORT BOOL WINAPI SHGetPathFromIDListW(const void *list, WCHAR *path);

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void wide(const WCHAR *text) {
    char narrow[300];
    DWORD at = 0;
    while (text[at] != 0 && at < 299) {
        narrow[at] = (char)(text[at] < 0x80 ? text[at] : '?');
        at++;
    }
    narrow[at] = 0;
    put(" path=[");
    put(narrow);
    put("]");
}

static void list_of(const unsigned char *list) {
    DWORD items = 0;
    WCHAR path[260];
    const unsigned char *at = list;
    while (at != NULL && (at[0] | at[1] << 8) != 0) {
        at += at[0] | at[1] << 8;
        items++;
    }
    number("items", items);
    path[0] = 0;
    number("got", (DWORD)SHGetPathFromIDListW(list, path));
    wide(path);
}

static void parse(const char *label, const WCHAR *name, DWORD mask) {
    void *list = (void *)0x11223344;
    DWORD attributes = 0x55667788u;
    long result;
    SetLastError(0x1234u);
    result = SHParseDisplayName(name, NULL, &list, mask, &attributes);
    put(label);
    number("mask", mask);
    number("result", (DWORD)result);
    number("error", GetLastError());
    number("attributes", attributes);
    number("null", list == NULL);
    if (result == 0 && list != NULL) {
        list_of(list);
        ILFree(list);
    }
    put("\r\n");
}

static void create(const char *label, const WCHAR *name) {
    void *list;
    SetLastError(0x1234u);
    list = ILCreateFromPathW(name);
    put(label);
    number("error", GetLastError());
    number("null", list == NULL);
    if (list != NULL) {
        list_of(list);
        ILFree(list);
    }
    put("\r\n");
}

#define BOTH(label, name)                 \
    do {                                  \
        parse(label, name, 0);            \
        create(label " create", name);    \
    } while (0)

static void run(const char *stage) {
    put("== ");
    put(stage);
    put("\r\n");
    BOTH("folder", L"C:\\sakepn\\Sub");
    BOTH("case", L"c:\\SAKEPN\\SUB");
    BOTH("trailing", L"C:\\sakepn\\Sub\\");
    BOTH("file", L"C:\\sakepn\\File.txt");
    BOTH("drive", L"C:\\");
    BOTH("colon", L"C:");
    BOTH("leaf", L"C:\\sakepn\\none");
    BOTH("middle", L"C:\\sakepn\\none\\deeper");
    BOTH("relative", L"sakepn");
    BOTH("slash", L"C:/sakepn");
    BOTH("dots", L"C:\\sakepn\\.\\Sub\\..");
    BOTH("star", L"C:\\sakepn\\*");
    BOTH("other drive", L"Q:\\sakepn");
    BOTH("empty", L"");
    BOTH("under file", L"C:\\sakepn\\File.txt\\x");
    parse("folder bits", L"C:\\sakepn\\Sub", 0x20000000u);
    parse("folder all", L"C:\\sakepn\\Sub", 0xFFFFFFFFu);
    parse("file all", L"C:\\sakepn\\File.txt", 0xFFFFFFFFu);
    parse("drive all", L"C:\\", 0xFFFFFFFFu);
    parse("leaf all", L"C:\\sakepn\\none", 0xFFFFFFFFu);
}

void entry(void) {
    HANDLE file;
    out = GetStdHandle((DWORD)-11);
    CreateDirectoryW(L"C:\\sakepn", NULL);
    CreateDirectoryW(L"C:\\sakepn\\Sub", NULL);
    file = CreateFileW(L"C:\\sakepn\\File.txt", 0x40000000u, 0, NULL, 2, 0x80, NULL);
    CloseHandle(file);
    run("before ole");
    line("ole", (DWORD)OleInitialize(NULL));
    run("after ole");
    OleUninitialize();
    run("uninitialized again");
    ExitProcess(42);
}
