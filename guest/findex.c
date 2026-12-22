/*
 * kernel32 の FindFirstFileExA・FindFirstFileExW と SetFileAttributesW の縦断シナリオ (体験版 35b2 の mono が使う)。
 *
 * - 返す面 (0: 普通、1: 8.3 の名前なし、2: 範囲の外)、無いファイル・ディレクトリ、探し方 1 と旗 2。
 * - 出力先の書き換わったバイトの範囲 (名前の後ろと別名の後ろに触れるか)。
 * - 変えた属性の読み戻しと、無いファイル。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI FindFirstFileExA(LPCSTR name, DWORD level, void *data, DWORD search, void *filter, DWORD flags);
IMPORT HANDLE WINAPI FindFirstFileExW(const WCHAR *name, DWORD level, void *data, DWORD search, void *filter, DWORD flags);
IMPORT BOOL WINAPI FindNextFileA(HANDLE find, void *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT BOOL WINAPI SetFileAttributesW(const WCHAR *name, DWORD attributes);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);

static DWORD data[200];

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234u);
}

static void wipe(void) {
    DWORD i;
    for (i = 0; i < 200; i++) {
        data[i] = 0xCCCCCCCCu;
    }
    SetLastError(1234u);
}

/* 0xCC でなくなったバイトの範囲。時刻と予約の欄 (4 から 28 と 36 から 44) は実行ごとに変わるので見ない。 */
static void touched(void) {
    const unsigned char *bytes = (const unsigned char *)data;
    DWORD i, from = 0, inside = 0;
    put("  touched");
    for (i = 0; i <= sizeof data; i++) {
        DWORD now = i < sizeof data && bytes[i] != 0xCC && !(i >= 4 && i < 28) && !(i >= 36 && i < 44);
        if (now && !inside) {
            from = i;
        }
        if (!now && inside) {
            put(" ");
            put_hex(from);
            put("-");
            put_hex(i);
        }
        inside = now;
    }
    put("\r\n");
}

static void show(const char *name, HANDLE find) {
    result(name, find != INVALID_HANDLE_VALUE);
    touched();
    if (find != INVALID_HANDLE_VALUE) {
        line("  attributes", data[0]);
        line("  size", data[8]);
        line("  name0", data[11]);
        line("  name1", data[12]);
        FindClose(find);
    }
}

static void files(void) {
    HANDLE file, find;
    CreateDirectoryA("findex", NULL);
    file = CreateFileA("findex\\One.txt", GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    WriteFile(file, "abc", 3, &data[0], NULL);
    CloseHandle(file);
    CreateDirectoryA("findex\\sub", NULL);
    wipe();
    show("find.w", FindFirstFileExW(L"findex\\one.txt", 0, data, 0, NULL, 0));
    wipe();
    show("find.w.basic", FindFirstFileExW(L"findex\\one.txt", 1, data, 0, NULL, 0));
    wipe();
    show("find.w.level2", FindFirstFileExW(L"findex\\one.txt", 2, data, 0, NULL, 0));
    wipe();
    show("find.w.missing", FindFirstFileExW(L"findex\\two.txt", 0, data, 0, NULL, 0));
    wipe();
    show("find.w.missing_directory", FindFirstFileExW(L"findex\\none\\two.txt", 0, data, 0, NULL, 0));
    wipe();
    show("find.w.missing_all", FindFirstFileExW(L"findex\\none\\*", 1, data, 0, NULL, 0));
    wipe();
    show("find.a", FindFirstFileExA("findex\\one.txt", 0, data, 0, NULL, 0));
    wipe();
    show("find.a.missing", FindFirstFileExA("C:/.sake-none", 0, data, 0, NULL, 0));
    wipe();
    show("find.w.large", FindFirstFileExW(L"findex\\one.txt", 0, data, 0, NULL, 2));
    wipe();
    show("find.w.directories", FindFirstFileExW(L"findex\\one.txt", 0, data, 1, NULL, 0));
    wipe();
    find = FindFirstFileExA("findex\\*", 1, data, 0, NULL, 0);
    result("find.a.all", find != INVALID_HANDLE_VALUE);
    do {
        touched();
        line("  name", data[11] & (((data[11] >> 8) & 0xFFu) ? 0xFFFFFFFFu : 0xFFFFu));
        line("  alternate", ((const unsigned char *)data)[304]);
        wipe();
    } while (FindNextFileA(find, data));
    result("find.a.end", 0);
    FindClose(find);
    SetLastError(1234u);
    result("set.w", (DWORD)SetFileAttributesW(L"findex\\one.txt", 0x2020));
    line("  now", GetFileAttributesA("findex\\one.txt"));
    SetLastError(1234u);
    result("set.w.missing", (DWORD)SetFileAttributesW(L"findex\\two.txt", 0x20));
    DeleteFileA("findex\\one.txt");
    RemoveDirectoryA("findex\\sub");
    RemoveDirectoryA("findex");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("findex: start\r\n");
    files();
    put("findex: end\r\n");
    ExitProcess(42);
}
