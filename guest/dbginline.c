/*
 * dbghelp の inline の文脈の関数。PDB の無い像には inline の記録が無い。
 * 実行ファイルは marker_one を export する。
 */
#include "out.h"

typedef unsigned long long U64;

typedef struct {
    DWORD size;
    DWORD type_index;
    U64 reserved[2];
    DWORD index;
    DWORD symbol_size;
    U64 module;
    DWORD flags;
    U64 value;
    U64 address;
    DWORD reg;
    DWORD scope;
    DWORD tag;
    DWORD name_length;
    DWORD max_name;
    unsigned short name[1];
} SYMBOL_INFOW_;

IMPORT BOOL WINAPI SymInitialize(HANDLE process, LPCSTR path, BOOL invade);
IMPORT BOOL WINAPI SymCleanup(HANDLE process);
IMPORT DWORD WINAPI SymAddrIncludeInlineTrace(HANDLE process, U64 address);
IMPORT BOOL WINAPI SymQueryInlineTrace(HANDLE process, U64 start, DWORD start_context, U64 start_return, U64 current, DWORD *context,
                                       DWORD *index);
IMPORT BOOL WINAPI SymFromInlineContextW(HANDLE process, U64 address, DWORD context, U64 *displacement, SYMBOL_INFOW_ *symbol);
IMPORT BOOL WINAPI SymGetLineFromInlineContextW(HANDLE process, U64 address, DWORD context, U64 module, DWORD *displacement, void *line);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

void marker_one(void) {
    put("");
}

static void number(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void answered(const char *label, const char *kind, DWORD answer) {
    DWORD error = GetLastError();
    put(label);
    put(".");
    put(kind);
    number("answer", answer);
    number("error", error);
}

static union {
    SYMBOL_INFOW_ info;
    unsigned char bytes[88 + 64 * 2];
} symbol;

static void from_context(const char *label, HANDLE process, U64 address, DWORD context, DWORD size, DWORD room) {
    U64 displacement = 0x2a2a2a2a;
    unsigned i;
    BOOL r;
    for (i = 0; i < sizeof symbol; i++) symbol.bytes[i] = 0x2a;
    symbol.info.size = size;
    symbol.info.max_name = room;
    SetLastError(0xdeadbeef);
    r = SymFromInlineContextW(process, address, context, &displacement, &symbol.info);
    answered(label, "symbol", (DWORD)r);
    number("displacement", (DWORD)displacement);
    if (r) {
        number("type_index", symbol.info.type_index);
        number("index", symbol.info.index);
        number("size", symbol.info.symbol_size);
        number("module", symbol.info.module == (SIZE_T)GetModuleHandleA(0));
        number("module_zero", symbol.info.module == 0);
        number("flags", symbol.info.flags);
        number("value", (DWORD)symbol.info.value);
        number("address", symbol.info.address == (SIZE_T)marker_one);
        number("register", symbol.info.reg);
        number("scope", symbol.info.scope);
        number("tag", symbol.info.tag);
        number("name_length", symbol.info.name_length);
        put(" name=");
        for (i = 0; i < 64; i++) {
            char one[2];
            one[0] = (char)symbol.info.name[i];
            one[1] = 0;
            if (symbol.info.name[i] == 0x2a2a) one[0] = '*';
            if (!one[0]) break;
            put(one);
        }
    }
    put("\r\n");
}

/* IMAGEHLP_LINEW64 の大きさ。番地の欄が 4 バイトか 8 バイトかで違う。 */
#define LINE_SIZE (sizeof(void *) == 4 ? 24 : 40)

static void line_of(const char *label, HANDLE process, U64 address, DWORD context, DWORD size) {
    static DWORD line[10];
    DWORD displacement = 0x2a2a2a2a;
    BOOL r;
    line[0] = size;
    SetLastError(0xdeadbeef);
    r = SymGetLineFromInlineContextW(process, address, context, 0, &displacement, line);
    answered(label, "line", (DWORD)r);
    number("displacement", displacement);
    put("\r\n");
}

static void traced(const char *label, HANDLE process, U64 address) {
    DWORD context = 0x2a2a2a2a, index = 0x2a2a2a2a, count;
    BOOL r;
    SetLastError(0xdeadbeef);
    count = SymAddrIncludeInlineTrace(process, address);
    answered(label, "include", count);
    put("\r\n");
    SetLastError(0xdeadbeef);
    r = SymQueryInlineTrace(process, address, 0, address, address, &context, &index);
    answered(label, "query", (DWORD)r);
    number("context", context);
    number("index", index);
    put("\r\n");
}

static void all(const char *label, HANDLE process, U64 address) {
    traced(label, process, address);
    from_context(label, process, address, 0, 88, 64);
    line_of(label, process, address, 0, LINE_SIZE);
}

void entry(void) {
    HANDLE self;
    U64 inside;
    out = GetStdHandle((DWORD)-11);
    self = GetCurrentProcess();
    inside = (SIZE_T)marker_one;

    all("before", self, inside);
    SymInitialize(self, 0, FALSE);
    all("empty", self, inside);
    SymCleanup(self);
    SymInitialize(self, 0, TRUE);
    all("one", self, inside);
    all("inside", self, inside + 1);
    all("outside", self, 0x1000);
    from_context("ignore", self, inside, 0xffffffff, 88, 64);
    from_context("walked", self, inside, 0x5a4b0100, 88, 64);
    from_context("caller", self, inside, 0x5a4b8100, 88, 64);
    from_context("narrow.size", self, inside, 0, 0, 64);
    from_context("short.name", self, inside, 0, 88, 4);
    from_context("exact.name", self, inside, 0, 88, 10);
    line_of("ignore", self, inside, 0xffffffff, LINE_SIZE);
    line_of("walked", self, inside, 0x5a4b0100, LINE_SIZE);
    line_of("no.size", self, inside, 0, 0);
    line_of("no.size.outside", self, 0x1000, 0, 0);
    put("dbginline: end\r\n");
    SymCleanup(self);
    ExitProcess(42);
}
