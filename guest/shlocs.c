/*
 * SHGetFolderLocation と SHGetSpecialFolderLocation を同じプロセスで繰り返したときの最後のエラーと、道筋の関数の初めての
 * 問い合わせの扱いへの影響。各呼び出しの前に最後のエラーを 0x1234 にする。
 */
#include "out.h"

IMPORT LONG WINAPI SHGetFolderLocation(HANDLE owner, int folder, HANDLE token, DWORD reserved, void **idl);
IMPORT LONG WINAPI SHGetSpecialFolderLocation(HANDLE owner, int folder, void **idl);
IMPORT BOOL WINAPI SHGetSpecialFolderPathW(HANDLE owner, unsigned short *path, int folder, BOOL create);
IMPORT void WINAPI ILFree(void *idl);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);

#define MARK 0x1234

static unsigned short wide[600];

static void note(const char *name, int folder, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put(".");
    put_hex((DWORD)folder);
    put(" got=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void location(int folder) {
    void *idl = NULL;
    SetLastError(MARK);
    note("loc", folder, (DWORD)SHGetFolderLocation(NULL, folder, NULL, 0, &idl));
    ILFree(idl);
}

static void special_location(int folder) {
    void *idl = NULL;
    SetLastError(MARK);
    note("special.loc", folder, (DWORD)SHGetSpecialFolderLocation(NULL, folder, &idl));
    ILFree(idl);
}

static void path(int folder) {
    SetLastError(MARK);
    note("path", folder, (DWORD)SHGetSpecialFolderPathW(NULL, wide, folder, FALSE));
}

void entry(void) {
    static const int FOLDERS[] = {0x05, 0x1A, 0x28, 0x23, 0x24, 0x25};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shlocs: start\r\n");
    for (i = 0; i < sizeof(FOLDERS) / sizeof(FOLDERS[0]); i++) {
        location(FOLDERS[i]);
        location(FOLDERS[i]);
        path(FOLDERS[i]);
        location(FOLDERS[i]);
    }
    special_location(0x1C);
    special_location(0x1C);
    location(0x1C);
    special_location(0x05);
    path(0x26);
    location(0x26);
    location(0x26);
    location(0x11);
    location(0x11);
    put("shlocs: end\r\n");
    ExitProcess(42);
}
