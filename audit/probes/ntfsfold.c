/*
 * 検査ゲスト: NTFS が同じ名前と見なす UTF-16 の語の組を全て書く。0x20..0xFFFF の語 c (サロゲートと名前に
 * 使えない文字を除く) について、順に "u" c という名前を CREATE_NEW で作り、既にあれば FindFirstFileW で
 * 先に作ったどの名前と同じかを読む。行: <c>=<同じと見なされた先の語>、作れなければ <c>!<最後のエラー>。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef struct {
    DWORD attributes;
    DWORD times[6];
    DWORD size_high;
    DWORD size_low;
    DWORD reserved0;
    DWORD reserved1;
    WCHAR name[260];
    WCHAR alternate[14];
} FIND_DATAW;

IMPORT HANDLE WINAPI CreateFileW(const WCHAR *name, DWORD access, DWORD share, LPVOID security, DWORD disposition, DWORD flags, HANDLE templ);
IMPORT HANDLE WINAPI FindFirstFileW(const WCHAR *pattern, FIND_DATAW *data);
IMPORT BOOL WINAPI FindClose(HANDLE find);
IMPORT BOOL WINAPI SetCurrentDirectoryA(LPCSTR name);

#define INVALID ((HANDLE)(~0u))

static int forbidden(DWORD c) {
    return c == '"' || c == '*' || c == '/' || c == ':' || c == '<' || c == '>' || c == '?' || c == '\\' || c == '|' ||
           (c >= 0xD800 && c <= 0xDFFF);
}

void entry(void) {
    DWORD c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA("ntfsfold", NULL);
    SetCurrentDirectoryA("ntfsfold");
    for (c = 0x20; c <= 0xFFFF; c++) {
        WCHAR name[3];
        HANDLE h;
        if (forbidden(c)) {
            continue;
        }
        name[0] = 'u';
        name[1] = (WCHAR)c;
        name[2] = 0;
        h = CreateFileW(name, 0x40000000u, 0, NULL, 1u /* CREATE_NEW */, 0x80u, NULL);
        if (h != INVALID) {
            CloseHandle(h);
            continue;
        }
        if (GetLastError() == 80u /* ERROR_FILE_EXISTS */) {
            FIND_DATAW data;
            HANDLE f = FindFirstFileW(name, &data);
            put_hex(c);
            if (f == INVALID) {
                put("=?");
                put_hex(GetLastError());
            } else {
                put("=");
                put_hex(data.name[1]);
                if (data.name[2] != 0) {
                    put("+");
                }
                FindClose(f);
            }
            put("\r\n");
        } else {
            put_hex(c);
            put("!");
            put_hex(GetLastError());
            put("\r\n");
        }
    }
    ExitProcess(42);
}
