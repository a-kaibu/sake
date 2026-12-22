#include "out.h"

/* 機械の量を尋ねる関数 (GlobalMemoryStatusEx・GetLogicalProcessorInformation) の欄の関係。値は機械で違うので関係だけを書く。 */

typedef struct {
    DWORD length;
    DWORD load;
    unsigned long long total_phys, avail_phys, total_page, avail_page, total_virtual, avail_virtual, avail_extended;
} MEMORYEX;

typedef struct {
    DWORD length, load, total_phys, avail_phys, total_page, avail_page, total_virtual, avail_virtual;
} MEMORY;

typedef struct {
    DWORD mask;
    DWORD relation;
    unsigned char data[16];
} LOGICAL;

IMPORT BOOL WINAPI GlobalMemoryStatusEx(MEMORYEX *status);
IMPORT void WINAPI GlobalMemoryStatus(MEMORY *status);
IMPORT BOOL WINAPI GetLogicalProcessorInformation(LOGICAL *buffer, DWORD *length);
IMPORT void WINAPI GetSystemInfo(DWORD *info);

static MEMORYEX ex;
static LOGICAL logical[512];

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void wipe(void) {
    DWORD i;
    unsigned char *bytes = (unsigned char *)&ex;
    for (i = 0; i < sizeof ex; i++) {
        bytes[i] = 0xCC;
    }
}

static void memory(void) {
    static const DWORD bad[] = {0, 32, 56, 60, 63, 65, 72, 128};
    MEMORY old;
    DWORD i;
    for (i = 0; i < 8; i++) {
        wipe();
        ex.length = bad[i];
        SetLastError(1234u);
        result("memory.bad", (DWORD)GlobalMemoryStatusEx(&ex));
        line("  length", ex.length);
        line("  load", ex.load);
        line("  total", (DWORD)ex.total_phys);
    }
    wipe();
    ex.length = 64;
    SetLastError(1234u);
    result("memory", (DWORD)GlobalMemoryStatusEx(&ex));
    line("  length", ex.length);
    line("  load.percent", ex.load <= 100);
    line("  phys.order", ex.avail_phys <= ex.total_phys);
    line("  page.order", ex.avail_page <= ex.total_page);
    line("  page.holds_phys", ex.total_page >= ex.total_phys);
    line("  phys.pages", (DWORD)ex.total_phys & 0xFFFu);
    line("  phys.avail_pages", (DWORD)ex.avail_phys & 0xFFFu);
    line("  page.pages", (DWORD)ex.total_page & 0xFFFu);
    line("  virtual.low", (DWORD)ex.total_virtual);
    line("  virtual.high", (DWORD)(ex.total_virtual >> 32));
    line("  virtual.order", ex.avail_virtual < ex.total_virtual);
    line("  extended.low", (DWORD)ex.avail_extended);
    line("  extended.high", (DWORD)(ex.avail_extended >> 32));
    old.length = 0;
    GlobalMemoryStatus(&old);
    line("  old.virtual", old.total_virtual == (DWORD)ex.total_virtual);
    line("  old.avail_virtual", old.avail_virtual == (DWORD)ex.avail_virtual);
}

static void processors(void) {
    DWORD info[9], need = 0, length, i, cores = 0, packages = 0, nodes = 0, caches = 0, others = 0, core_mask = 0, zero_flags = 1, reserved = 1;
    GetSystemInfo(info);
    SetLastError(1234u);
    result("logical.query", (DWORD)GetLogicalProcessorInformation(NULL, &need));
    line("  whole", need % sizeof(LOGICAL));
    line("  any", need != 0);
    length = need - 1;
    SetLastError(1234u);
    logical[0].mask = 0xCCCCCCCCu;
    result("logical.short", (DWORD)GetLogicalProcessorInformation(logical, &length));
    line("  need", length == need);
    line("  untouched", logical[0].mask);
    length = sizeof logical;
    SetLastError(1234u);
    result("logical", (DWORD)GetLogicalProcessorInformation(logical, &length));
    line("  length", length == need);
    for (i = 0; i < length / sizeof(LOGICAL); i++) {
        LOGICAL *entry = &logical[i];
        DWORD j;
        switch (entry->relation) {
        case 0:
            cores++;
            core_mask |= entry->mask;
            zero_flags &= entry->data[0] <= 1;
            for (j = 1; j < 16; j++) {
                reserved &= entry->data[j] == 0;
            }
            break;
        case 1:
            nodes++;
            for (j = 4; j < 16; j++) {
                reserved &= entry->data[j] == 0;
            }
            break;
        case 2:
            caches++;
            break;
        case 3:
            packages++;
            for (j = 0; j < 16; j++) {
                reserved &= entry->data[j] == 0;
            }
            break;
        default:
            others++;
            break;
        }
    }
    line("  cores", cores != 0);
    line("  nodes", nodes != 0);
    line("  caches", caches != 0);
    line("  packages", packages != 0);
    line("  others", others);
    line("  masks", core_mask == info[4]);
    line("  smt_flag", zero_flags);
    line("  reserved", reserved);
    line("  first", logical[0].relation);
    SetLastError(1234u);
    result("logical.null", (DWORD)GetLogicalProcessorInformation(NULL, NULL));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("machinfo: start\r\n");
    memory();
    processors();
    put("machinfo: end\r\n");
    ExitProcess(42);
}
