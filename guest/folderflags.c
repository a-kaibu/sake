/*
 * 特別なフォルダーの問い合わせの旗を問うゲスト。
 *
 * フォルダーごとに旗の無い問い合わせを先に二度行い、次に旗を一つずつ変えて尋ねる。道筋は旗の無い答えと同じなら same、
 * 環境変数の名前で始まればそのまま、他は other と書く。各呼び出しの前に最後のエラーを 0x1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT LONG WINAPI SHGetFolderPathA(HANDLE owner, int folder, HANDLE token, DWORD kind, char *path);
IMPORT BOOL WINAPI SHGetSpecialFolderPathA(HANDLE owner, char *path, int folder, BOOL create);
IMPORT LONG WINAPI SHGetSpecialFolderLocation(HANDLE owner, int folder, void **list);
IMPORT LONG WINAPI SHGetFolderLocation(HANDLE owner, int folder, HANDLE token, DWORD reserved, void **list);
IMPORT BOOL WINAPI SHGetPathFromIDListA(const void *list, char *path);
IMPORT LONG WINAPI SHGetKnownFolderPath(const DWORD *id, DWORD flags, HANDLE token, WCHAR **path);
IMPORT void WINAPI CoTaskMemFree(void *memory);
IMPORT void WINAPI SetLastError(DWORD code);

static const int FOLDERS[] = {0x05, 0x1A, 0x1C, 0x10, 0x11, 0x7F};
static const DWORD FLAGS[] = {0x8000, 0x4000, 0x2000, 0x1000, 0x0400, 0x0200, 0x0100, 0xC000, 0x9000, 0x4800, 0xE000};
static const DWORD KNOWN_FLAGS[] = {0,      0x100,  0x400,   0x600,   0x1000,  0x2000,  0x4000,   0x8000,
                                    0xC000, 0x10000, 0x20000, 0x40000, 0x80000, 0x100000, 1};
static const DWORD IDS[][4] = {
    {0xFDD39AD0u, 0x46AF238Fu, 0x856CB4ADu, 0xC7690348u}, /* Documents */
    {0x3EB685DBu, 0x4CF665F9u, 0xEFE33AA0u, 0x3D9F7265u}, /* RoamingAppData */
};

static char plain[300];

static int same(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static void write_path(const char *path) {
    put(" path=");
    put(same(path, plain) ? "same" : path[0] == '%' ? path : path[0] == 0 ? "empty" : "other");
}

static void begin(const char *label, DWORD folder, DWORD flags) {
    put(label);
    put(" ");
    put_hex(folder);
    put(" ");
    put_hex(flags);
    SetLastError(0x1234);
}

static void result(DWORD value) {
    DWORD error = GetLastError();
    put(" value=");
    put_hex(value);
    put(" error=");
    put_hex(error);
}

static void folder_path(int folder, DWORD flags, DWORD kind) {
    char path[300];
    LONG value;
    path[0] = '?';
    path[1] = 0;
    begin("path", (DWORD)folder, flags | (kind << 24));
    value = SHGetFolderPathA(NULL, folder | (int)flags, NULL, kind, path);
    result((DWORD)value);
    if (path[0] != '?') {
        write_path(path);
    }
    put("\r\n");
}

static void special(int folder, DWORD flags) {
    char path[300];
    BOOL value;
    path[0] = '?';
    path[1] = 0;
    begin("special", (DWORD)folder, flags);
    value = SHGetSpecialFolderPathA(NULL, path, folder | (int)flags, FALSE);
    result((DWORD)value);
    if (path[0] != '?') {
        write_path(path);
    }
    put("\r\n");
}

static void located(LONG value, void *list) {
    char path[300];
    result((DWORD)value);
    if (value == 0 && list != NULL) {
        path[0] = 0;
        if (SHGetPathFromIDListA(list, path)) {
            write_path(path);
        }
        CoTaskMemFree(list);
    }
    put("\r\n");
}

static void location(int folder, DWORD flags) {
    void *list = NULL;
    begin("location", (DWORD)folder, flags);
    located(SHGetSpecialFolderLocation(NULL, folder | (int)flags, &list), list);
}

static void folder_location(int folder, DWORD flags, DWORD reserved) {
    void *list = NULL;
    begin("folder location", (DWORD)folder, flags | (reserved << 24));
    located(SHGetFolderLocation(NULL, folder | (int)flags, NULL, reserved, &list), list);
}

static void known(DWORD which, DWORD flags) {
    WCHAR *wide = NULL;
    char path[300];
    LONG value;
    DWORD i = 0;
    begin("known", which, flags);
    value = SHGetKnownFolderPath(IDS[which], flags, NULL, &wide);
    result((DWORD)value);
    if (value == 0 && wide != NULL) {
        while (wide[i] != 0 && i + 1 < sizeof path) {
            path[i] = (char)wide[i];
            i++;
        }
        path[i] = 0;
        SHGetFolderPathA(NULL, which == 0 ? 0x05 : 0x1A, NULL, 0, plain);
        write_path(path);
    }
    if (wide != NULL) {
        CoTaskMemFree(wide);
    }
    put("\r\n");
}

void entry(void) {
    DWORD i, f;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("folderflags: start\r\n");
    for (i = 0; i < sizeof FOLDERS / sizeof FOLDERS[0]; i++) {
        int folder = FOLDERS[i];
        plain[0] = 0;
        SHGetFolderPathA(NULL, folder, NULL, 0, plain);
        folder_path(folder, 0, 0);
        folder_path(folder, 0, 0);
        for (f = 0; f < sizeof FLAGS / sizeof FLAGS[0]; f++) {
            folder_path(folder, FLAGS[f], 0);
        }
        folder_path(folder, 0, 1);
        folder_path(folder, 0x2000, 1);
        folder_path(folder, 0, 2);
        folder_path(folder, 0, 3);
        for (f = 0; f < sizeof FLAGS / sizeof FLAGS[0]; f++) {
            special(folder, FLAGS[f]);
        }
        for (f = 0; f < sizeof FLAGS / sizeof FLAGS[0]; f++) {
            if ((FLAGS[f] & 0x1000) == 0) {
                location(folder, FLAGS[f]);
            }
        }
        folder_location(folder, 0, 2);
        folder_location(folder, 0x4000, 0);
    }
    for (i = 0; i < 2; i++) {
        for (f = 0; f < sizeof KNOWN_FLAGS / sizeof KNOWN_FLAGS[0]; f++) {
            known(i, KNOWN_FLAGS[f]);
        }
    }
    put("folderflags: done\r\n");
    ExitProcess(42);
}
