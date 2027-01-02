/*
 * dbghelp の番地からの問い: 名前・行・モジュール・関数の表。
 * 実行ファイルは marker_one と marker_two を export する。
 */
#include "out.h"

typedef struct {
    DWORD size;
    DWORD type;
    unsigned long long reserved[2];
    DWORD index;
    DWORD length;
    unsigned long long base;
    DWORD flags;
    unsigned long long value;
    unsigned long long address;
    DWORD reg;
    DWORD scope;
    DWORD tag;
    DWORD name_len;
    DWORD max_name_len;
    char name[1];
} SYMBOL;

typedef struct {
    DWORD size;
    char *key;
    DWORD line;
    char *file;
    unsigned long long address;
} LINE;

IMPORT BOOL WINAPI SymInitialize(HANDLE process, LPCSTR path, BOOL invade);
IMPORT BOOL WINAPI SymCleanup(HANDLE process);
IMPORT DWORD WINAPI SymSetOptions(DWORD options);
IMPORT BOOL WINAPI SymFromAddr(HANDLE process, unsigned long long address, unsigned long long *displacement, SYMBOL *symbol);
IMPORT BOOL WINAPI SymGetLineFromAddr64(HANDLE process, unsigned long long address, DWORD *displacement, LINE *line);
IMPORT void *WINAPI SymFunctionTableAccess64(HANDLE process, unsigned long long address);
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

/*
 * 大きさはコードの長さで変わるので、次のシンボルまでの長さとの差を書く (どれも 0)。
 * marker_two の次は別の節のシンボルなので、0 でないこと (1) を書く。
 */
static DWORD measured(unsigned long long symbol, DWORD length) {
    if (symbol == (SIZE_T)marker_two) return length != 0;
    if (symbol == (SIZE_T)marker_one) return length - (DWORD)((SIZE_T)marker_two - (SIZE_T)marker_one);
    if (symbol == (SIZE_T)zz_first) return length - (DWORD)((SIZE_T)marker_one - (SIZE_T)zz_first);
    return length;
}

static union {
    SYMBOL symbol;
    char room[sizeof(SYMBOL) + 64];
} at;

static void named(const char *label, HANDLE process, unsigned long long address, DWORD size, DWORD room) {
    unsigned long long displacement = 0x55;
    BOOL r;
    HANDLE exe = GetModuleHandleA(0);
    unsigned i;
    for (i = 0; i < sizeof at.room; i++) at.room[i] = 0x2a;
    at.symbol.size = size;
    at.symbol.max_name_len = room;
    SetLastError(0xdeadbeef);
    r = SymFromAddr(process, address, &displacement, &at.symbol);
    put(label);
    number("answer", (DWORD)r);
    number("error", GetLastError());
    number("displacement", (DWORD)displacement);
    if (r) {
        number("base", at.symbol.base == (unsigned long long)(SIZE_T)exe);
        number("nobase", at.symbol.base == 0);
        number("found", at.symbol.address == address - displacement);
        number("size", at.symbol.size);
        number("type", at.symbol.type);
        number("index", at.symbol.index);
        number("reserved0", (DWORD)at.symbol.reserved[0]);
        number("reserved1", (DWORD)at.symbol.reserved[1]);
        number("length", measured(address - displacement, at.symbol.length));
        number("flags", at.symbol.flags);
        number("value", (DWORD)at.symbol.value);
        number("register", at.symbol.reg);
        number("scope", at.symbol.scope);
        number("tag", at.symbol.tag);
        number("namelen", at.symbol.name_len);
        put(" name=");
        for (i = 0; i < 12; i++) {
            put(" ");
            put_hex((unsigned char)at.symbol.name[i]);
        }
    }
    put("\r\n");
}

static void lined(const char *label, HANDLE process, unsigned long long address, DWORD size) {
    static LINE line;
    DWORD displacement = 0x55;
    BOOL r;
    line.size = size;
    SetLastError(0xdeadbeef);
    r = SymGetLineFromAddr64(process, address, &displacement, &line);
    put(label);
    number("answer", (DWORD)r);
    number("error", GetLastError());
    number("displacement", displacement);
    put("\r\n");
}

static void table(const char *label, HANDLE process, unsigned long long address) {
    const DWORD *found;
    DWORD begin = (DWORD)(address - (SIZE_T)GetModuleHandleA(0));
    SetLastError(0xdeadbeef);
    found = SymFunctionTableAccess64(process, address);
    put(label);
    number("found", found != 0);
    number("error", GetLastError());
    if (found && sizeof(void *) == 8) {
        number("covers", found[0] <= begin && begin < found[1]);
        number("start", found[0] == begin);
        number("in_image", (SIZE_T)found >= (SIZE_T)GetModuleHandleA(0) && (SIZE_T)found < (SIZE_T)GetModuleHandleA(0) + 0x100000);
    }
    put("\r\n");
}

static void asked(HANDLE self) {
    unsigned long long one = (SIZE_T)marker_one;
    HANDLE exe = GetModuleHandleA(0);
    named("one", self, one, 88, 32);
    named("one.inside", self, one + 3, 88, 32);
    named("two", self, (SIZE_T)marker_two, 88, 32);
    named("first", self, (SIZE_T)zz_first, 88, 32);
    named("data", self, (SIZE_T)&data_word, 88, 32);
    named("after.data", self, (SIZE_T)&data_word + 0x40, 88, 32);
    named("after.last", self, (SIZE_T)marker_two + 0x400, 88, 32);
    named("exact", self, one, 88, 10);
    named("header", self, (SIZE_T)exe + 0x40, 88, 32);
    named("outside", self, 0x1000, 88, 32);
    named("short", self, one, 88, 4);
    named("badsize", self, one, 40, 32);
    lined("line", self, one, sizeof(LINE));
    lined("line.badsize", self, one, 8);
    lined("line.outside", self, 0x1000, sizeof(LINE));
    table("table", self, one);
    table("table.inside", self, one + 3);
    table("table.header", self, (SIZE_T)exe + 0x40);
    table("table.outside", self, 0x1000);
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
    SymInitialize(self, 0, FALSE);
    put("empty\r\n");
    named("one", self, (SIZE_T)marker_one, 88, 32);
    lined("line", self, (SIZE_T)marker_one, sizeof(LINE));
    table("table", self, (SIZE_T)marker_one);
    SymCleanup(self);
    put("dbgaddr: end\r\n");
    ExitProcess(42);
}
