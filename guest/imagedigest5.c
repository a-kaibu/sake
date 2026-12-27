/* ImageGetDigestStream の、再配置・資源の節・範囲の端の決まりの実測。 */
#include "imagedigest.h"

static SECTION sec[8];
static DIRECTORY dir[8];
static SHAPE s;

/* base_dirs の並び: 0 export, 1 import, 2 resource, 3 cert(4), 4 reloc(5), 5 debug(6), 6 iat(12) */
static void reset(void) {
    for (int i = 0; i < COUNT(base_sections); i++) sec[i] = base_sections[i];
    for (int i = 0; i < COUNT(base_dirs); i++) dir[i] = base_dirs[i];
    s = base();
    s.sections = sec;
    s.dirs = dir;
}

static void one(const char *what, DWORD level) { shaped(what, &s, level); }


static void failing(const char *what, DWORD at, DWORD value) {
    build(&s); imports(); word(at, value); run(what, 0);
}

static void plus_thunks(const char *what, DWORD low, DWORD high) {
    build(&s); imports();
    DWORD t[6] = {0x60b0, 0, low, high, 0, 0};
    for (int i = 0; i < 6; i++) word(0x680 + 4 * i, t[i]);
    run(what, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    reset(); dir[2].rva = 0x4080; dir[2].size = 0; one("rsrc_zero_mid", 0);
    reset(); dir[6].rva = 0x6180; failing("no_desc_with_iat", 0x640, 0);
    reset(); dir[6].index = 13; dir[1].rva = 0x200; word(0, 0); one("imports_in_header", 0);
    reset(); dir[1].rva = 0x3010; one("imports_in_bss", 0);
    reset(); dir[2].rva = 0x100; dir[2].size = 0x10; one("rsrc_in_header", 0);
    reset(); dir[6].rva = 0x100; one("iat_in_header", 0);
    reset(); dir[6].index = 13; failing("thunk_in_header", 0x650, 0x100);
    reset(); dir[6].index = 13; failing("ilt_in_header", 0x640, 0x100);
    reset(); s.plus = 1; s.optional = 240; dir[6].index = 13; plus_thunks("plus_two", 7, 0x80000000u);
    reset(); s.plus = 1; s.optional = 240; dir[6].index = 13; plus_thunks("plus_low_zero", 0, 1);
    reset(); dir[2].rva = 0x6000; dir[2].size = 0x50; one("rsrc_over_stamp", 0);
    reset(); s.lfanew = 0x41; one("lfanew_odd", 0);
    reset(); s.lfanew = 0x20; one("lfanew_low", 0);
    reset(); sec[0].raw = 0x100; sec[0].raw_size = 0x40; one("raw_in_headers", 0);
    reset(); sec[0].name = ".debug"; sec[0].vaddr = 0x8000; one("two_debug", 0);
    ExitProcess(0);
}
