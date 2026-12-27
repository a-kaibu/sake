/*
 * kernel32 の lstrcpyW と lstrcatW の縦断シナリオ:
 *
 * - 写す普通の使い方と空の文字列。
 * - NULL や読めない・書けないアドレス (例外を関数の中で捕まえて 0 を返すか)。
 * - 書き先や読み元がページの終わりで予約だけのページに掛かるとき、どこまで書くか (2 バイトに揃った位置と、
 *   揃っていない位置で文字がページを跨ぐとき)。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値 (書き先からの差) と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef WCHAR *LPWSTR;
typedef const WCHAR *LPCWSTR;

IMPORT LPWSTR WINAPI lstrcpyW(LPWSTR to, LPCWSTR from);
IMPORT LPWSTR WINAPI lstrcatW(LPWSTR to, LPCWSTR from);

#define MARK 1234u
#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define PAGE_READWRITE 0x04u

static const WCHAR constant[] = { 'c', 'o', 'n', 0 };
static const WCHAR hello[] = { 'h', 0x3053, 'l', 'l', 'o', 0 };
static const WCHAR empty[] = { 0 };
static const WCHAR six[] = { 'a', 'b', 'c', 'd', 'e', 'f', 0 };
static const WCHAR one[] = { 'a', 0 };

/* 値を書き先からの差 (NULL なら 0xFFFFFFFF、バイトで数える) と最後のエラーで書く。 */
static void copied(const char *name, LPWSTR got, const void *to) {
    DWORD error = GetLastError();
    line(name, got == NULL ? 0xFFFFFFFFu : (DWORD)((const char *)got - (const char *)to));
    put(name);
    put(".error=");
    put_hex(error);
    put("\r\n");
}

/* `count` バイトを書く。 */
static void bytes(const char *name, const void *at, DWORD count) {
    DWORD i;
    put(name);
    put(".bytes=");
    for (i = 0; i < count; i++) {
        put_hex(((const unsigned char *)at)[i]);
        put(" ");
    }
    put("\r\n");
}

static void fill(void *at, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        ((unsigned char *)at)[i] = 'Z';
    }
}

/* lstrcatW の行。`even` と `odd` は確保したページの終わりから 4 バイトと 5 バイト手前。 */
static void cat(char *even, char *odd) {
    static const WCHAR tail[] = { 'c', 'd', 0x3053, 0 };
    static const WCHAR two[] = { 'x', 'y', 0 };
    WCHAR buf[16];
    WCHAR *at = (WCHAR *)even;

    fill(buf, sizeof buf);
    buf[0] = 'a'; buf[1] = 'b'; buf[2] = 0;
    SetLastError(MARK);
    copied("cat.ok", lstrcatW(buf, tail), buf);
    bytes("cat.ok", buf, 14);
    fill(buf, sizeof buf);
    buf[0] = 0;
    SetLastError(MARK);
    copied("cat.into_empty", lstrcatW(buf, two), buf);
    bytes("cat.into_empty", buf, 8);
    fill(buf, sizeof buf);
    buf[0] = 'q'; buf[1] = 0;
    SetLastError(MARK);
    copied("cat.empty_from", lstrcatW(buf, empty), buf);
    bytes("cat.empty_from", buf, 6);
    SetLastError(MARK);
    copied("cat.null_to", lstrcatW(NULL, one), NULL);
    fill(buf, sizeof buf);
    buf[0] = 'q'; buf[1] = 0;
    SetLastError(MARK);
    copied("cat.null_from", lstrcatW(buf, NULL), buf);
    bytes("cat.null_from", buf, 6);
    fill(buf, sizeof buf);
    buf[0] = 'q'; buf[1] = 0;
    SetLastError(MARK);
    copied("cat.bad_from", lstrcatW(buf, (LPCWSTR)0x10), buf);
    bytes("cat.bad_from", buf, 6);
    SetLastError(MARK);
    copied("cat.readonly", lstrcatW((LPWSTR)constant, one), constant);
    bytes("cat.readonly", constant, 8);
    at[0] = 'a'; at[1] = 0;
    SetLastError(MARK);
    copied("cat.edge", lstrcatW(at, six), at);
    bytes("cat.edge", at, 4);
    at[0] = 'a'; at[1] = 0;
    SetLastError(MARK);
    copied("cat.edge_fits", lstrcatW(at, empty), at);
    bytes("cat.edge_fits", at, 4);
    at[0] = 'a'; at[1] = 'b';
    SetLastError(MARK);
    copied("cat.edge_unterminated", lstrcatW(at, one), at);
    bytes("cat.edge_unterminated", at, 4);
    at[0] = 'a'; at[1] = 'b';
    fill(buf, sizeof buf);
    buf[0] = 'q'; buf[1] = 0;
    SetLastError(MARK);
    copied("cat.edge_from", lstrcatW(buf, at), buf);
    bytes("cat.edge_from", buf, 10);
    /* 書き先が 2 バイトに揃わない。 */
    fill(odd, 5);
    odd[0] = 'a'; odd[1] = 0; odd[2] = 0; odd[3] = 0;
    SetLastError(MARK);
    copied("cat.odd", lstrcatW((LPWSTR)odd, six), odd);
    bytes("cat.odd", odd, 5);
    odd[0] = 'a'; odd[1] = 0; odd[2] = 'b'; odd[3] = 0; odd[4] = 'c';
    fill(buf, sizeof buf);
    buf[0] = 'q'; buf[1] = 0;
    SetLastError(MARK);
    copied("cat.odd_from", lstrcatW(buf, (LPCWSTR)odd), buf);
    bytes("cat.odd_from", buf, 10);
}

void entry(void) {
    WCHAR buf[16];
    char *page;
    char *even;
    char *odd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lstrw: start\r\n");
    page = (char *)VirtualAlloc(NULL, 0x2000, MEM_RESERVE, PAGE_READWRITE);
    VirtualAlloc(page, 0x1000, MEM_COMMIT, PAGE_READWRITE);
    even = page + 0xFFC;
    odd = page + 0xFFB;

    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.ok", lstrcpyW(buf, hello), buf);
    bytes("cpy.ok", buf, 14);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.empty", lstrcpyW(buf, empty), buf);
    bytes("cpy.empty", buf, 4);
    SetLastError(MARK);
    copied("cpy.null_to", lstrcpyW(NULL, one), NULL);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.null_from", lstrcpyW(buf, NULL), buf);
    bytes("cpy.null_from", buf, 4);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.bad_from", lstrcpyW(buf, (LPCWSTR)0x10), buf);
    bytes("cpy.bad_from", buf, 4);
    SetLastError(MARK);
    copied("cpy.readonly", lstrcpyW((LPWSTR)constant, one), constant);
    bytes("cpy.readonly", constant, 4);
    fill(even, 4);
    SetLastError(MARK);
    copied("cpy.edge", lstrcpyW((LPWSTR)even, six), even);
    bytes("cpy.edge", even, 4);
    fill(even, 4);
    SetLastError(MARK);
    copied("cpy.edge_fits", lstrcpyW((LPWSTR)even, one), even);
    bytes("cpy.edge_fits", even, 4);
    fill(odd, 5);
    SetLastError(MARK);
    copied("cpy.odd", lstrcpyW((LPWSTR)odd, six), odd);
    bytes("cpy.odd", odd, 5);
    even[0] = 'a'; even[1] = 0; even[2] = 'b'; even[3] = 0;
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.edge_from", lstrcpyW(buf, (LPCWSTR)even), buf);
    bytes("cpy.edge_from", buf, 8);
    odd[0] = 'a'; odd[1] = 0; odd[2] = 'b'; odd[3] = 0; odd[4] = 'c';
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.odd_from", lstrcpyW(buf, (LPCWSTR)odd), buf);
    bytes("cpy.odd_from", buf, 8);
    cat(even, odd);
    put("lstrw: end\r\n");
    ExitProcess(42);
}
