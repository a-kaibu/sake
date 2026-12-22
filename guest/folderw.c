/*
 * 特別なフォルダーの UTF-16 の道筋の縦断シナリオ (shell32 の SHGetKnownFolderPath・SHGetFolderPathW、体験版 35b2 の
 * Unity と mono が使う)。道筋は利用者の名前を含むので、C:\Users\ で始まるかと決まった名前で終わるかだけを書く。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT LONG WINAPI SHGetKnownFolderPath(const DWORD *id, DWORD flags, HANDLE token, WCHAR **path);
IMPORT LONG WINAPI SHGetFolderPathW(HANDLE owner, int folder, HANDLE token, DWORD flags, WCHAR *path);
IMPORT void WINAPI CoTaskMemFree(void *block);

static WCHAR buffer[300];

static int starts(const WCHAR *text, const WCHAR *prefix) {
    while (*prefix) {
        if (*text++ != *prefix++) {
            return 0;
        }
    }
    return 1;
}

static int ends(const WCHAR *text, const WCHAR *suffix) {
    const WCHAR *t = text;
    const WCHAR *s = suffix;
    while (*t) {
        t++;
    }
    while (*s) {
        s++;
    }
    while (s > suffix) {
        if (t == text || *--t != *--s) {
            return 0;
        }
    }
    return 1;
}

static void note(const char *name, LONG hr) {
    DWORD error = GetLastError();
    put(name);
    put(" hr=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
}

static void known(const char *name, DWORD a, DWORD b, DWORD c, DWORD d, DWORD flags, const WCHAR *suffix) {
    DWORD id[4];
    WCHAR *path = (WCHAR *)0x12345678;
    LONG hr;
    id[0] = a;
    id[1] = b;
    id[2] = c;
    id[3] = d;
    SetLastError(1234u);
    hr = SHGetKnownFolderPath(id, flags, NULL, &path);
    note(name, hr);
    if (hr == 0) {
        put(" users=");
        put_hex((DWORD)starts(path, L"C:\\Users\\"));
        put(" suffix=");
        put_hex((DWORD)ends(path, suffix));
        CoTaskMemFree(path);
    } else {
        put(" path=");
        put_hex((DWORD)path);
    }
    put("\r\n");
}

static void folder(const char *name, int which, HANDLE token, DWORD flags, const WCHAR *suffix) {
    LONG hr;
    DWORD i, touched = 0;
    for (i = 0; i < 300; i++) {
        buffer[i] = 0xCCCC;
    }
    SetLastError(1234u);
    hr = SHGetFolderPathW(NULL, which, token, flags, buffer);
    note(name, hr);
    if (hr == 0) {
        put(" users=");
        put_hex((DWORD)starts(buffer, L"C:\\Users\\"));
        put(" suffix=");
        put_hex((DWORD)ends(buffer, suffix));
    } else {
        put(" first=");
        put_hex(buffer[0]);
    }
    for (i = 0; i < 300; i++) {
        if (buffer[i] != 0xCCCC) {
            touched = i + 1;
        }
    }
    put(" beyond=");
    put_hex(touched == 260);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("folderw: start\r\n");
    known("locallow", 0xA520A1A4u, 0x4FF61780u, 0x731618BDu, 0x16AFC543u, 0, L"\\AppData\\LocalLow");
    known("locallow.again", 0xA520A1A4u, 0x4FF61780u, 0x731618BDu, 0x16AFC543u, 0, L"\\AppData\\LocalLow");
    known("documents", 0xFDD39AD0u, 0x46AF238Fu, 0x856CB4ADu, 0xC7690348u, 0, L"\\Documents");
    known("roaming", 0x3EB685DBu, 0x4CF665F9u, 0xEFE33AA0u, 0x3D9F7265u, 0, L"\\AppData\\Roaming");
    known("local", 0xF1B32785u, 0x4FCF6FBAu, 0x8E7B559Du, 0x9170157Fu, 0, L"\\AppData\\Local");
    known("unknown", 1, 2, 3, 4, 0, L"");
    known("locallow.create", 0xA520A1A4u, 0x4FF61780u, 0x731618BDu, 0x16AFC543u, 0x8000u, L"\\AppData\\LocalLow");
    folder("personal", 5, NULL, 0, L"\\Documents");
    folder("personal.create", 0x8005, NULL, 0, L"\\Documents");
    folder("personal.default", 5, NULL, 1, L"\\Documents");
    folder("appdata", 0x1A, NULL, 0, L"\\AppData\\Roaming");
    folder("local_appdata", 0x1C, NULL, 0, L"\\AppData\\Local");
    folder("common_appdata", 0x23, NULL, 0, L"C:\\ProgramData");
    folder("profile", 0x28, NULL, 0, L"");
    folder("windows", 0x24, NULL, 0, L"C:\\WINDOWS");
    folder("system", 0x25, NULL, 0, L"C:\\WINDOWS\\system32");
    folder("unknown", 0x7F, NULL, 0, L"");
    folder("type", 5, NULL, 2, L"");
    put("folderw: end\r\n");
    ExitProcess(42);
}
