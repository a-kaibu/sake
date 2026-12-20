/*
 * 根のディレクトリの一覧の縦断シナリオ (kernel32 の FindFirstFileA・FindNextFileA)。古い体験版は現在のディレクトリを
 * 一覧するのに `.\*.*` を探し、`.` と `..` を飛ばす。根のディレクトリには `.` と `..` が無い (NTFS)。
 *
 * - <名前>.found: 最初の答えが INVALID_HANDLE_VALUE か、最後のエラー (前に 1234 にする)。
 * - <名前>.dots: 一覧した名前のうち `.` と `..` の数と、最初の名前が `.` か。
 *
 * 根は SetCurrentDirectoryA("C:\\") の後の `.\*.*`・`*.*`、と `C:\*.*`・`\*.*`。比べに C:\Windows\*.* も。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD attributes;
    DWORD created[2];
    DWORD accessed[2];
    DWORD written[2];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved0;
    DWORD reserved1;
    char name[260];
    char alternate[14];
} FIND_DATA;

IMPORT HANDLE WINAPI FindFirstFileA(LPCSTR pattern, FIND_DATA *data);
IMPORT BOOL WINAPI FindNextFileA(HANDLE find, FIND_DATA *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR path);
IMPORT DWORD WINAPI GetCurrentDirectoryA(DWORD size, char *buffer);

#define MARK 1234u
#define INVALID ((HANDLE)0xFFFFFFFFu)

static int same(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static void list(const char *label, const char *pattern) {
    FIND_DATA data;
    HANDLE find;
    DWORD dot = 0, dotdot = 0, first_dot, n = 0;
    SetLastError(MARK);
    find = FindFirstFileA(pattern, &data);
    put(label);
    put(".found=");
    put_hex(find == INVALID);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    if (find == INVALID) {
        return;
    }
    first_dot = same(data.name, ".");
    do {
        dot += same(data.name, ".");
        dotdot += same(data.name, "..");
        n++;
    } while (n < 100000 && FindNextFileA(find, &data));
    FindClose(find);
    put(label);
    put(".dots=");
    put_hex(dot);
    put(",");
    put_hex(dotdot);
    put(" first_dot=");
    put_hex(first_dot);
    put("\r\n");
}

void entry(void) {
    char saved[300];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rootfind: start\r\n");
    GetCurrentDirectoryA(sizeof saved, saved);
    SetLastError(MARK);
    put("cd_root=");
    put_hex(SetCurrentDirectoryA("C:\\"));
    put("\r\n");
    list("dot_star", ".\\*.*");
    list("star", "*.*");
    list("drive_star", "C:\\*.*");
    list("slash_star", "\\*.*");
    list("windows_star", "C:\\Windows\\*.*");
    SetCurrentDirectoryA(saved);
    put("rootfind: exit\r\n");
    ExitProcess(42);
}
