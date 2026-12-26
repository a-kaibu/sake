/*
 * 特別なフォルダーの道筋を返す shell32 の関数 (SHGetSpecialFolderPathW・SHGetFolderPathA・SHGetFolderLocation・
 * SHGetPathFromIDListW・ILFree) と IsUserAnAdmin の縦断シナリオ。利用者の名前は機械ごとなので * に置き換える。
 * 各呼び出しの前に最後のエラーを 0x1234 にする。
 */
#include "out.h"

IMPORT BOOL WINAPI IsUserAnAdmin(void);
IMPORT BOOL WINAPI SHGetSpecialFolderPathW(HANDLE owner, unsigned short *path, int folder, BOOL create);
IMPORT LONG WINAPI SHGetFolderPathA(HANDLE owner, int folder, HANDLE token, DWORD kind, char *path);
IMPORT LONG WINAPI SHGetFolderLocation(HANDLE owner, int folder, HANDLE token, DWORD reserved, void **idl);
IMPORT BOOL WINAPI SHGetPathFromIDListW(const void *idl, unsigned short *path);
IMPORT void WINAPI ILFree(void *idl);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234

static char text[600];
static unsigned short wide[600];

/* 利用者のフォルダーの名前を * にして出す。 */
static void shown(const char *path) {
    static const char USERS[] = "C:\\Users\\";
    DWORD i = 0;
    DWORD n = 0;
    char safe[600];
    while (USERS[i] != 0 && path[i] == USERS[i])
        i++;
    if (USERS[i] == 0 && !(path[i] == 'P' && path[i + 1] == 'u' && path[i + 2] == 'b')) {
        DWORD skip = i;
        while (path[skip] != 0 && path[skip] != '\\')
            skip++;
        put(USERS);
        put("*");
        path += skip;
    }
    for (i = 0; path[i] != 0 && n + 1 < sizeof(safe); i++)
        safe[n++] = path[i];
    safe[n] = 0;
    put(safe);
}

static void narrowed(void) {
    DWORD i;
    for (i = 0; wide[i] != 0 && i + 1 < sizeof(text); i++)
        text[i] = wide[i] < 0x80 ? (char)wide[i] : '?';
    text[i] = 0;
}

static void fill(void) {
    DWORD i;
    for (i = 0; i < sizeof(text); i++)
        text[i] = '#';
    text[sizeof(text) - 1] = 0;
    for (i = 0; i < 600; i++)
        wide[i] = '#';
    wide[599] = 0;
}

static void result(const char *name, int number, DWORD value, DWORD error, int written) {
    put(name);
    put(".");
    put_hex((DWORD)number);
    put(" got=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put(" ");
    if (written)
        shown(text);
    else
        put("(untouched)");
    put("\r\n");
}

static void special(int folder, BOOL create) {
    BOOL ok;
    DWORD error;
    fill();
    SetLastError(MARK);
    ok = SHGetSpecialFolderPathW(NULL, wide, folder, create);
    error = GetLastError();
    narrowed();
    result(create ? "special.create" : "special", folder, (DWORD)ok, error, wide[0] != '#');
}

static void folder_a(int folder, DWORD kind) {
    LONG hr;
    DWORD error;
    fill();
    SetLastError(MARK);
    hr = SHGetFolderPathA(NULL, folder, NULL, kind, text);
    error = GetLastError();
    result(kind == 0 ? "a" : "a.default", folder, (DWORD)hr, error, text[0] != '#');
}

/* ITEMIDLIST の項目の数。項目の中身は機械ごとなので出さない。 */
static DWORD items(const void *idl) {
    const unsigned char *at = idl;
    DWORD count = 0;
    while (at[0] != 0 || at[1] != 0) {
        at += at[0] | (at[1] << 8);
        count++;
    }
    return count;
}

static void location(int folder, DWORD reserved) {
    void *idl = (void *)0x12345678;
    LONG hr;
    DWORD error;
    BOOL ok;
    SetLastError(MARK);
    hr = SHGetFolderLocation(NULL, folder, NULL, reserved, &idl);
    error = GetLastError();
    put("loc.");
    put_hex((DWORD)folder);
    put(" got=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
    put(idl == NULL ? " idl=null" : idl == (void *)0x12345678 ? " idl=kept" : " idl=given");
    put("\r\n");
    if (hr != 0 || idl == NULL || idl == (void *)0x12345678)
        return;
    line("loc.items", items(idl));
    fill();
    SetLastError(MARK);
    ok = SHGetPathFromIDListW(idl, wide);
    error = GetLastError();
    narrowed();
    result("loc.path", folder, (DWORD)ok, error, wide[0] != '#');
    SetLastError(MARK);
    ILFree(idl);
    line("loc.free.error", GetLastError());
}

void entry(void) {
    static const int FOLDERS[] = {0x05, 0x1A, 0x1C, 0x28, 0x23, 0x24, 0x25, 0x26, 0x29, 0x2A, 0x2B, 0x2C, 0x14,
                                  0x02, 0x0B, 0x10, 0x16, 0x17, 0x18, 0x19, 0x2D, 0x2E, 0x11, 0x3F, 0x7F};
    DWORD i;
    DWORD count = sizeof(FOLDERS) / sizeof(FOLDERS[0]);
    DWORD error;
    BOOL admin;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shpaths: start\r\n");
    SetLastError(MARK);
    admin = IsUserAnAdmin();
    error = GetLastError();
    line("admin", (DWORD)admin);
    line("admin.error", error);
    for (i = 0; i < count; i++) {
        special(FOLDERS[i], FALSE);
        special(FOLDERS[i], FALSE);
    }
    special(0x05, TRUE);
    special(0x1A, TRUE);
    special(0x8005, FALSE);
    for (i = 0; i < count; i++)
        folder_a(FOLDERS[i], 0);
    folder_a(0x05, 1);
    folder_a(0x05, 2);
    folder_a(0x8005, 0);
    for (i = 0; i < count; i++)
        location(FOLDERS[i], 0);
    location(0x8005, 0);
    location(0x05, 1);
    fill();
    SetLastError(MARK);
    admin = SHGetPathFromIDListW(NULL, wide);
    error = GetLastError();
    narrowed();
    result("path.null", 0, (DWORD)admin, error, wide[0] != '#');
    SetLastError(MARK);
    ILFree(NULL);
    line("free.null.error", GetLastError());
    put("shpaths: end\r\n");
    ExitProcess(42);
}
