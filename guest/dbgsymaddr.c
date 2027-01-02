/*
 * dbghelp の SymGetSymFromAddr64 と UnDecorateSymbolName。
 * 実行ファイルは marker_one と marker_two を export する。
 */
#include "out.h"

typedef struct {
    DWORD size;
    unsigned long long address;
    DWORD length;
    DWORD flags;
    DWORD max_name_len;
    char name[1];
} SYMBOL64;

IMPORT BOOL WINAPI SymInitialize(HANDLE process, LPCSTR path, BOOL invade);
IMPORT BOOL WINAPI SymCleanup(HANDLE process);
IMPORT DWORD WINAPI SymSetOptions(DWORD options);
IMPORT BOOL WINAPI SymGetSymFromAddr64(HANDLE process, unsigned long long address, unsigned long long *displacement, SYMBOL64 *symbol);
IMPORT DWORD WINAPI UnDecorateSymbolName(LPCSTR name, char *out, DWORD room, DWORD flags);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

int data_word = 7;

void zz_first(void) {
    put("");
    put("z");
}

void marker_one(void) {
    put("");
}

void marker_two(void) {
    put("");
    put("");
}

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static union {
    SYMBOL64 symbol;
    char room[sizeof(SYMBOL64) + 64];
} at;

static void named(const char *label, HANDLE process, unsigned long long address, DWORD size, DWORD room) {
    unsigned long long displacement = 0x55;
    BOOL r;
    unsigned i;
    for (i = 0; i < sizeof at.room; i++) at.room[i] = 0x2a;
    at.symbol.size = size;
    at.symbol.max_name_len = room;
    SetLastError(0xdeadbeef);
    r = SymGetSymFromAddr64(process, address, &displacement, &at.symbol);
    put(label);
    number("answer", (DWORD)r);
    number("error", GetLastError());
    number("displacement", (DWORD)displacement);
    if (r) {
        number("found", at.symbol.address == address - displacement);
        number("size", at.symbol.size);
        /* 大きさはコードの長さで変わるので、0 かどうかだけを書く。 */
        number("sized", at.symbol.length != 0);
        number("flags", at.symbol.flags);
        number("room", at.symbol.max_name_len);
        put(" name=");
        for (i = 0; i < 12; i++) {
            put(" ");
            put_hex((unsigned char)at.symbol.name[i]);
        }
    }
    put("\r\n");
}

static void plain(const char *name, DWORD flags, DWORD room) {
    static char to[128];
    unsigned i;
    DWORD r;
    for (i = 0; i < sizeof to - 1; i++) to[i] = 0x2a;
    to[sizeof to - 1] = 0;
    SetLastError(0xdeadbeef);
    r = UnDecorateSymbolName(name, to, room, flags);
    put(name);
    number("answer", r);
    /* 成功した呼び出しの残す値は、初めの呼び出しだけ違う内部の処理の名残。 */
    if (!r) number("error", GetLastError());
    put(" text=");
    put(r ? to : "");
    put("\r\n");
}

static void asked(HANDLE self) {
    unsigned long long one = (SIZE_T)marker_one;
    HANDLE exe = GetModuleHandleA(0);
    named("one", self, one, 32, 32);
    named("one.inside", self, one + 3, 32, 32);
    named("data", self, (SIZE_T)&data_word, 32, 32);
    named("header", self, (SIZE_T)exe + 0x40, 32, 32);
    named("outside", self, 0x1000, 32, 32);
    named("short", self, one, 32, 4);
    named("exact", self, one, 32, 9);
    named("equal", self, one, 32, 10);
    named("one.more", self, one, 32, 11);
    named("room.zero", self, one, 32, 0);
    named("data.zero", self, (SIZE_T)&data_word, 32, 0);
    named("data.short", self, (SIZE_T)&data_word, 32, 3);
    named("size.zero", self, one, 0, 32);
    named("size.small", self, one, 8, 32);
    named("size.big", self, one, 64, 32);
}

void entry(void) {
    HANDLE self;
    out = GetStdHandle((DWORD)-11);
    self = GetCurrentProcess();
    SymSetOptions(0x10);
    put("before\r\n");
    asked(self);
    SymInitialize(self, 0, TRUE);
    put("loaded\r\n");
    asked(self);
    SymCleanup(self);
    plain("?f@@YAXH@Z", 0, 128);
    plain("?f@@YAXH@Z", 0x1000, 128);
    plain("plain", 0, 128);
    plain("?f@@YAXH@Z", 0, 8);
    put("dbgsymaddr: end\r\n");
    ExitProcess(42);
}
