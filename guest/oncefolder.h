/* プロセスで初めの特別なフォルダーの問い合わせの最後のエラーを書く部品 (oncefolder*.c)。 */
#ifndef SAKE_GUEST_ONCEFOLDER_H
#define SAKE_GUEST_ONCEFOLDER_H

#include "out.h"

typedef unsigned short WCHAR;

IMPORT LONG WINAPI SHGetKnownFolderPath(const DWORD *id, DWORD flags, HANDLE token, WCHAR **path);
IMPORT LONG WINAPI SHGetFolderPathW(HANDLE owner, int folder, HANDLE token, DWORD flags, WCHAR *path);
IMPORT BOOL WINAPI SHGetSpecialFolderPathA(HANDLE owner, char *path, int folder, BOOL create);

static WCHAR buffer[300];

static void answer(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put(" value=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static inline void local_low(void) {
    static const DWORD id[4] = {0xA520A1A4u, 0x4FF61780u, 0x731618BDu, 0x16AFC543u};
    WCHAR *path;
    answer("known.locallow", (DWORD)SHGetKnownFolderPath(id, 0, NULL, &path));
}

static inline void documents(void) {
    static const DWORD id[4] = {0xFDD39AD0u, 0x46AF238Fu, 0x856CB4ADu, 0xC7690348u};
    WCHAR *path;
    answer("known.documents", (DWORD)SHGetKnownFolderPath(id, 0, NULL, &path));
}

static inline void folder(const char *name, int which) {
    answer(name, (DWORD)SHGetFolderPathW(NULL, which, NULL, 0, buffer));
}

static inline void special(void) {
    answer("special.appdata", (DWORD)SHGetSpecialFolderPathA(NULL, (char *)buffer, 0x1A, FALSE));
}

static void calls(void);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(1234u);
    calls();
    ExitProcess(42);
}

#endif
