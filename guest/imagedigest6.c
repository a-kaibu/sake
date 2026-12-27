/* ImageGetDigestStream の、再配置・資源の節・範囲の範囲の重なりの実測。 */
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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    reset(); dir[2].size = 0x400; one("rsrc_spills_debug", 1);
    reset(); dir[2].rva = 0x4100; dir[2].size = 0x180; one("rsrc_spills_part", 1);
    reset(); dir[2].rva = 0x6000; dir[2].size = 0x400; one("rsrc_spills_table_order", 1);
    reset(); sec[0].raw = 0x100; sec[0].raw_size = 0x40; dir[2].rva = 0x110; dir[2].size = 0x10; one("rsrc_in_header_raw", 0);
    reset(); sec[0].raw = 0x100; sec[0].raw_size = 0x40; dir[6].rva = 0x110; one("iat_in_header_raw", 0);
    reset(); sec[0].raw = 0x100; sec[0].raw_size = 0x40; word(0, 0); dir[6].index = 13; failing("thunk_in_header_raw", 0x650, 0x110);
    reset(); dir[2].rva = 0x6040; dir[2].size = 0x10; one("rsrc_on_import", 4);
    reset(); dir[2].rva = 0x6000; dir[2].size = 0x200; one("rsrc_eats_import", 0);
    reset(); dir[1].rva = 0x6040; sec[5].raw = 0xfc0; sec[5].raw_size = 0x80; one("imports_at_page_end", 0);
    ExitProcess(0);
}
