/*
 * 実行ファイルのイメージのページへの VirtualProtect を問うゲスト。コードの節・見出しのページ・書き込める
 * データの節 (書くまで PAGE_WRITECOPY) の権限を変え (動いているコードのページは実行できる権限の間だけで変える)、返る前の権限と、後の VirtualQuery の見え方を書く。
 * 節をまたぐ範囲、イメージの終わりを越える範囲、前の権限の置き場が NULL のときも問う。アドレスは
 * イメージの基底との差で書き、各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef struct {
    DWORD base;
    DWORD allocation;
    DWORD allocation_protect;
    DWORD size;
    DWORD state;
    DWORD protect;
    DWORD type;
} Info;

IMPORT DWORD WINAPI VirtualQuery(const void *address, Info *info, DWORD length);
IMPORT BOOL WINAPI VirtualProtect(void *address, DWORD size, DWORD protect, DWORD *old);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

#define MARK 1234u
#define PAGE 4096u

__attribute__((aligned(4096))) static char data_pages[4 * PAGE] = {1};

static DWORD module;

static void query(const char *name, const void *at) {
    Info info;
    DWORD got;
    SetLastError(MARK);
    got = VirtualQuery(at, &info, sizeof info);
    put(name);
    put(".query ret=");
    put_hex(got);
    put(" base=");
    put_hex(info.base - module);
    put(" size=");
    put_hex(info.size);
    put(" state=");
    put_hex(info.state);
    put(" protect=");
    put_hex(info.protect);
    put(" allocation_protect=");
    put_hex(info.allocation_protect);
    put("\r\n");
}

static void protect(const char *name, const void *at, DWORD size, DWORD value) {
    DWORD old = 0xCCCCCCCCu;
    BOOL got;
    SetLastError(MARK);
    got = VirtualProtect((void *)at, size, value, &old);
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put(" old=");
    put_hex(old);
    put("\r\n");
}

/* 前の権限の置き場を NULL にして問う。 */
static void null_old(const char *name, const void *at, DWORD size, DWORD value) {
    BOOL got;
    SetLastError(MARK);
    got = VirtualProtect((void *)at, size, value, NULL);
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static DWORD page_of(const void *at) {
    return (DWORD)at & ~(PAGE - 1);
}

void entry(void) {
    const char *text;
    const char *header;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("vprotimg: start\r\n");
    module = (DWORD)GetModuleHandleA(NULL);
    header = (const char *)module;
    text = (const char *)page_of((const void *)entry);

    query("text.before", text);
    protect("text.rwx", text, 1, 0x40);
    query("text.rwx", text);
    protect("text.exec_writecopy", text, PAGE, 0x80);
    query("text.exec_writecopy", text);
    protect("text.back", text, PAGE, 0x20);
    query("text.back", text);

    query("header.before", header);
    protect("header.rw", header, 16, 0x04);
    query("header.rw", header);
    protect("header.back", header, 16, 0x02);
    query("header.back", header);

    query("data.before", &data_pages[0]);
    protect("data.rw", &data_pages[0], PAGE, 0x04);
    query("data.rw", &data_pages[0]);
    protect("data.ro", &data_pages[0], PAGE, 0x02);
    query("data.ro", &data_pages[0]);
    protect("data.writecopy", &data_pages[0], PAGE, 0x08);
    query("data.writecopy", &data_pages[0]);
    data_pages[0] = 9;
    query("data.written", &data_pages[0]);
    protect("data.after_write", &data_pages[0], PAGE, 0x08);
    query("data.after_write", &data_pages[0]);
    protect("data.two_pages", &data_pages[PAGE], 2 * PAGE, 0x40);
    query("data.two_pages", &data_pages[PAGE]);
    query("data.two_pages_next", &data_pages[3 * PAGE]);

    protect("span.text_to_header", header, (DWORD)(text - header) + PAGE, 0x40);
    query("span.header", header);
    query("span.text", text);
    protect("span.restore_header", header, PAGE, 0x02);
    protect("span.restore_text", text, PAGE, 0x20);

    protect("bad.zero_size", &data_pages[2 * PAGE], 0, 0x04);
    protect("bad.flags", &data_pages[2 * PAGE], PAGE, 0x00);
    protect("bad.beyond", &data_pages[3 * PAGE], 0x10000000u, 0x04);
    null_old("bad.null_old", text, PAGE, 0x20);
    null_old("bad.null_old_zero_size", text, 0, 0x20);
    null_old("bad.null_old_flags", text, PAGE, 0x00);
    null_old("bad.null_old_beyond", &data_pages[3 * PAGE], 0x10000000u, 0x04);
    null_old("bad.null_old_change", &data_pages[2 * PAGE], PAGE, 0x02);
    query("bad.null_old_change", &data_pages[2 * PAGE]);
    put("vprotimg: end\r\n");
    ExitProcess(42);
}
