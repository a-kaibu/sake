/*
 * 番地に触れるかを問う縦断シナリオ (kernel32 の IsBadReadPtr・IsBadCodePtr・IsBadStringPtrA・IsBadStringPtrW)。
 *
 * 頁 4 枚を取り、読める・読み書きできる・触れない・見張りの権限を付け、頁の中・端・境を越える範囲と、長さ 0・溢れる長さで問う。
 * 文字列は、終わりの 0 が触れる所にある・無い、上限の長さが先に来る。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI IsBadReadPtr(const void *at, DWORD bytes);
IMPORT BOOL WINAPI IsBadCodePtr(const void *at);
IMPORT BOOL WINAPI IsBadStringPtrA(const void *text, DWORD most);
IMPORT BOOL WINAPI IsBadStringPtrW(const void *text, DWORD most);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, DWORD size, DWORD protect, DWORD *old);

#define MARK 1234u
#define PAGE 4096u
#define PAGE_NOACCESS 0x01u
#define PAGE_READONLY 0x02u
#define PAGE_EXECUTE_READ 0x20u
#define PAGE_GUARD 0x100u

static char *pages;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void read_at(const char *label, const void *at, DWORD bytes) {
    DWORD result;
    SetLastError(MARK);
    result = (DWORD)IsBadReadPtr(at, bytes);
    put("read ");
    put(label);
    /* 番地から決まる長さは実行ごとに違うので書かない。 */
    if (bytes < 0x10000u || bytes == 0xFFFFFFFFu) {
        put_value(" bytes", bytes);
    }
    put_value(" result", result);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void code_at(const char *label, const void *at) {
    DWORD result;
    SetLastError(MARK);
    result = (DWORD)IsBadCodePtr(at);
    put("code ");
    put(label);
    put_value(" result", result);
    put_value(" error", GetLastError());
    put("\r\n");
}

static void text_at(const char *label, const void *at, DWORD most) {
    DWORD result;
    put("text ");
    put(label);
    put_value(" most", most);
    SetLastError(MARK);
    result = (DWORD)IsBadStringPtrA(at, most);
    put_value(" a", result);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    result = (DWORD)IsBadStringPtrW(at, most);
    put_value(" w", result);
    put_value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    DWORD old;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("badptr: start\r\n");
    pages = VirtualAlloc(NULL, 4 * PAGE, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    for (i = 0; i < 2 * PAGE; i++) {
        pages[i] = 'a';
    }
    VirtualProtect(pages + PAGE, PAGE, PAGE_READONLY, &old);
    VirtualProtect(pages + 2 * PAGE, PAGE, PAGE_NOACCESS, &old);
    read_at("null", NULL, 0);
    read_at("null", NULL, 1);
    read_at("low", (void *)0x1000u, 1);
    read_at("first", pages, 1);
    read_at("two_pages", pages, 2 * PAGE);
    read_at("into_noaccess", pages, 2 * PAGE + 1);
    read_at("over_noaccess", pages, 4 * PAGE);
    read_at("noaccess", pages + 2 * PAGE, 1);
    read_at("noaccess_zero", pages + 2 * PAGE, 0);
    read_at("last_byte", pages + 2 * PAGE - 1, 1);
    read_at("kernel", (void *)0x80000000u, 1);
    read_at("top", (void *)0xFFFFFFFFu, 1);
    read_at("wraps", pages, 0xFFFFFFFFu);
    read_at("wraps_over", pages + 1, 0u - (DWORD)pages);
    code_at("null", NULL);
    code_at("data", pages);
    code_at("noaccess", pages + 2 * PAGE);
    code_at("own", (const void *)&entry);
    code_at("top", (void *)0xFFFFFFFFu);
    text_at("null", NULL, 0);
    text_at("null", NULL, 1);
    text_at("noaccess", pages + 2 * PAGE, 0);
    text_at("noaccess", pages + 2 * PAGE, 1);
    text_at("runs_out", pages + 2 * PAGE - 8, 4);
    text_at("runs_out", pages + 2 * PAGE - 8, 5);
    text_at("runs_out", pages + 2 * PAGE - 8, 8);
    text_at("runs_out", pages + 2 * PAGE - 8, 9);
    text_at("runs_out", pages + 2 * PAGE - 8, 0xFFFFFFFFu);
    pages[PAGE - 4] = 0;
    pages[PAGE - 3] = 0;
    text_at("ends", pages + PAGE - 8, 0xFFFFFFFFu);
    text_at("own", "text", 0xFFFFFFFFu);
    VirtualProtect(pages, PAGE, PAGE_READWRITE | PAGE_GUARD, &old);
    read_at("guard", pages, 1);
    read_at("guard_again", pages, 1);
    VirtualProtect(pages, PAGE, PAGE_READWRITE | PAGE_GUARD, &old);
    text_at("guard", pages, 1);
    VirtualProtect(pages, PAGE, PAGE_READWRITE | PAGE_GUARD, &old);
    code_at("guard", pages);
    VirtualProtect(pages, PAGE, PAGE_EXECUTE_READ, &old);
    read_at("execute", pages, 1);
    code_at("execute", pages);
    put("badptr: end\r\n");
    ExitProcess(42);
}
