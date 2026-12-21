/*
 * kernel32 の文字列の関数の縦断シナリオ (lstrcpyA・lstrcpynA・lstrlenA・lstrcatA):
 *
 * - 写す・長さを数える普通の使い方。
 * - NULL や読めない・書けないアドレス (例外を関数の中で捕まえて 0 を返すか)。
 * - 書き先や読み元がページの終わりで予約だけのページに掛かるとき、どこまで書くか。
 * - lstrcpynA の長さ 0・1・足りない・足りる。
 *
 * 各行の前に最後のエラーを 1234 にし、関数の値 (書き先からの差) と最後のエラーを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef char *LPSTR;

IMPORT LPSTR WINAPI lstrcpyA(LPSTR to, LPCSTR from);
IMPORT LPSTR WINAPI lstrcpynA(LPSTR to, LPCSTR from, int max);
IMPORT int WINAPI lstrlenA(LPCSTR text);
IMPORT LPSTR WINAPI lstrcatA(LPSTR to, LPCSTR from);

#define MARK 1234u
#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define PAGE_READWRITE 0x04u

static const char constant[] = "lstr constant";

/* 値を書き先からの差 (NULL なら 0xFFFFFFFF) と最後のエラーで書く。 */
static void copied(const char *name, LPSTR got, const char *to) {
    DWORD error = GetLastError();
    line(name, got == NULL ? 0xFFFFFFFFu : (DWORD)(got - to));
    put(name);
    put(".error=");
    put_hex(error);
    put("\r\n");
}

/* `count` バイトを書く。 */
static void bytes(const char *name, const char *at, DWORD count) {
    DWORD i;
    put(name);
    put(".bytes=");
    for (i = 0; i < count; i++) {
        put_hex((unsigned char)at[i]);
        put(" ");
    }
    put("\r\n");
}

static void fill(char *at, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        at[i] = 'Z';
    }
}

static void counted(const char *name, LPCSTR text) {
    int got;
    DWORD error;
    SetLastError(MARK);
    got = lstrlenA(text);
    error = GetLastError();
    line(name, (DWORD)got);
    put(name);
    put(".error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    char buf[16];
    char *page;
    char *edge;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lstr: start\r\n");
    page = (char *)VirtualAlloc(NULL, 0x2000, MEM_RESERVE, PAGE_READWRITE);
    VirtualAlloc(page, 0x1000, MEM_COMMIT, PAGE_READWRITE);
    edge = page + 0xFFD;

    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.ok", lstrcpyA(buf, "hello"), buf);
    bytes("cpy.ok", buf, 8);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.empty", lstrcpyA(buf, ""), buf);
    bytes("cpy.empty", buf, 2);
    SetLastError(MARK);
    copied("cpy.null_to", lstrcpyA(NULL, "x"), NULL);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.null_from", lstrcpyA(buf, NULL), buf);
    bytes("cpy.null_from", buf, 2);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.bad_from", lstrcpyA(buf, (LPCSTR)0x10), buf);
    bytes("cpy.bad_from", buf, 2);
    SetLastError(MARK);
    copied("cpy.readonly", lstrcpyA((LPSTR)constant, "x"), constant);
    bytes("cpy.readonly", constant, 2);
    fill(edge, 3);
    SetLastError(MARK);
    copied("cpy.edge", lstrcpyA(edge, "abcdef"), edge);
    bytes("cpy.edge", edge, 3);
    fill(edge, 3);
    SetLastError(MARK);
    copied("cpy.edge_fits", lstrcpyA(edge, "ab"), edge);
    bytes("cpy.edge_fits", edge, 3);
    edge[0] = 'a';
    edge[1] = 'b';
    edge[2] = 'c';
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpy.edge_from", lstrcpyA(buf, edge), buf);
    bytes("cpy.edge_from", buf, 5);

    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.zero", lstrcpynA(buf, "hello", 0), buf);
    bytes("cpyn.zero", buf, 2);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.one", lstrcpynA(buf, "hello", 1), buf);
    bytes("cpyn.one", buf, 2);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.short", lstrcpynA(buf, "hello", 3), buf);
    bytes("cpyn.short", buf, 4);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.exact", lstrcpynA(buf, "hello", 6), buf);
    bytes("cpyn.exact", buf, 8);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.long", lstrcpynA(buf, "hello", 12), buf);
    bytes("cpyn.long", buf, 12);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.negative", lstrcpynA(buf, "hi", -1), buf);
    bytes("cpyn.negative", buf, 4);
    SetLastError(MARK);
    copied("cpyn.null_to", lstrcpynA(NULL, "x", 4), NULL);
    SetLastError(MARK);
    copied("cpyn.null_to_zero", lstrcpynA(NULL, "x", 0), NULL);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.null_from", lstrcpynA(buf, NULL, 4), buf);
    bytes("cpyn.null_from", buf, 2);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.null_from_one", lstrcpynA(buf, NULL, 1), buf);
    bytes("cpyn.null_from_one", buf, 2);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.null_from_zero", lstrcpynA(buf, NULL, 0), buf);
    bytes("cpyn.null_from_zero", buf, 2);
    edge[0] = 'a';
    edge[1] = 'b';
    edge[2] = 'c';
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.edge_from", lstrcpynA(buf, edge, 10), buf);
    bytes("cpyn.edge_from", buf, 5);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.edge_from_short", lstrcpynA(buf, edge, 3), buf);
    bytes("cpyn.edge_from_short", buf, 4);
    fill(buf, sizeof buf);
    SetLastError(MARK);
    copied("cpyn.edge_from_fits", lstrcpynA(buf, edge, 4), buf);
    bytes("cpyn.edge_from_fits", buf, 5);
    fill(edge, 3);
    SetLastError(MARK);
    copied("cpyn.edge", lstrcpynA(edge, "abcdef", 10), edge);
    bytes("cpyn.edge", edge, 3);
    fill(edge, 3);
    SetLastError(MARK);
    copied("cpyn.edge_fits", lstrcpynA(edge, "abcdef", 3), edge);
    bytes("cpyn.edge_fits", edge, 3);

    fill(buf, sizeof buf);
    buf[0] = 'a';
    buf[1] = 'b';
    buf[2] = 0;
    SetLastError(MARK);
    copied("cat.ok", lstrcatA(buf, "cde"), buf);
    bytes("cat.ok", buf, 8);
    fill(buf, sizeof buf);
    buf[0] = 0;
    SetLastError(MARK);
    copied("cat.into_empty", lstrcatA(buf, "xy"), buf);
    bytes("cat.into_empty", buf, 4);
    fill(buf, sizeof buf);
    buf[0] = 'q';
    buf[1] = 0;
    SetLastError(MARK);
    copied("cat.empty_from", lstrcatA(buf, ""), buf);
    bytes("cat.empty_from", buf, 4);
    SetLastError(MARK);
    copied("cat.null_to", lstrcatA(NULL, "x"), NULL);
    fill(buf, sizeof buf);
    buf[0] = 'q';
    buf[1] = 0;
    SetLastError(MARK);
    copied("cat.null_from", lstrcatA(buf, NULL), buf);
    bytes("cat.null_from", buf, 4);
    fill(buf, sizeof buf);
    buf[0] = 'q';
    buf[1] = 0;
    SetLastError(MARK);
    copied("cat.bad_from", lstrcatA(buf, (LPCSTR)0x10), buf);
    bytes("cat.bad_from", buf, 4);
    SetLastError(MARK);
    copied("cat.readonly", lstrcatA((LPSTR)constant, "x"), constant);
    bytes("cat.readonly", constant, 16);
    edge[0] = 'a';
    edge[1] = 0;
    edge[2] = 'Z';
    SetLastError(MARK);
    copied("cat.edge", lstrcatA(edge, "bcdef"), edge);
    bytes("cat.edge", edge, 3);
    edge[0] = 'a';
    edge[1] = 0;
    edge[2] = 'Z';
    SetLastError(MARK);
    copied("cat.edge_fits", lstrcatA(edge, "b"), edge);
    bytes("cat.edge_fits", edge, 3);
    edge[0] = 'a';
    edge[1] = 'b';
    edge[2] = 'c';
    SetLastError(MARK);
    copied("cat.edge_unterminated", lstrcatA(edge, "d"), edge);
    bytes("cat.edge_unterminated", edge, 3);
    edge[0] = 'a';
    edge[1] = 'b';
    edge[2] = 'c';
    fill(buf, sizeof buf);
    buf[0] = 'q';
    buf[1] = 0;
    SetLastError(MARK);
    copied("cat.edge_from", lstrcatA(buf, edge), buf);
    bytes("cat.edge_from", buf, 6);

    counted("len.ok", "hello");
    counted("len.empty", "");
    counted("len.null", NULL);
    counted("len.bad", (LPCSTR)0x10);
    edge[0] = 'a';
    edge[1] = 'b';
    edge[2] = 'c';
    counted("len.edge", edge);
    counted("len.dbcs", "\x82\xa0\x82\xa2");
    put("lstr: exit\r\n");
    ExitProcess(42);
}
