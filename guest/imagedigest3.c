/* ImageGetDigestStream の、再配置・資源の節・範囲の外の決まりの実測。 */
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
static void norsrc(void) { dir[2].rva = 0; dir[2].size = 0; }
static void one(const char *what, DWORD level) { shaped(what, &s, level); }
static void both(const char *what) { one(what, 0); one(what, 2); }

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* 再配置の表: sections 0 .data@2000, 1 .text@1000, 2 .bss@3000, 3 .rsrc@4000, 4 .debug@5000, 5 .rdata@6000 */
    reset(); dir[4].rva = 0x2010; both("reloc_data");
    reset(); dir[4].rva = 0x1010; both("reloc_text");
    reset(); dir[4].rva = 0x2010; norsrc(); both("reloc_data_norsrc");
    reset(); dir[4].rva = 0x1010; norsrc(); both("reloc_text_norsrc");
    reset(); dir[2].rva = 0x1000; dir[4].rva = 0x2010; both("rsrc_text_reloc_data");
    reset(); dir[2].rva = 0x6000; dir[2].size = 0x10; dir[4].rva = 0x2010; both("rsrc_rdata_reloc_data");
    reset(); sec[4].vaddr = 0x900; dir[4].rva = 0x2010; norsrc(); both("debug_low_reloc_data");
    reset(); sec[4].vaddr = 0x9000; norsrc(); both("debug_high_reloc_rdata");
    reset(); sec[4].vaddr = 0x9000; dir[4].rva = 0x2010; norsrc(); both("debug_high_reloc_data");
    reset(); sec[5].vaddr = 0x3800; dir[0].rva = 0; dir[1].size = 0; dir[5].rva = 0; dir[6].rva = 0; dir[4].rva = 0x3900; both("reloc_before_rsrc");
    reset(); sec[3].vaddr = 0x7000; dir[2].rva = 0x7000; both("rsrc_after_reloc");
    reset(); sec[2].vaddr = 0x6000; sec[2].vsize = 0x1000; both("reloc_overlap");
    reset(); dir[4].rva = 0x3010; both("reloc_bss");
    reset(); dir[4].rva = 0x6300; both("reloc_past_vsize");
    reset(); sec[5].vsize = 0x80; both("reloc_past_small_vsize");
    reset(); sec[5].vsize = 0; both("reloc_zero_vsize");
    /* 資源の節 */
    reset(); sec[3].raw_size = 0x80; dir[2].rva = 0x4100; dir[2].size = 0x20; one("rsrc_past_raw", 0);
    reset(); sec[3].vsize = 0; one("rsrc_zero_vsize", 0);
    reset(); sec[3].vsize = 0x1000; dir[2].size = 0x400; one("rsrc_big_vsize", 0);
    reset(); sec[2].vaddr = 0x4000; sec[2].vsize = 0x1000; one("rsrc_overlap", 0);
    reset(); sec[4].vaddr = 0x4000; one("rsrc_overlap_debug", 0);
    reset(); dir[2].rva = 0x3ff0; dir[2].size = 0x40; one("rsrc_straddle", 0);
    /* 範囲の外 */
    reset(); sec[0].raw = 0xf00; sec[0].raw_size = 0x100; one("raw_to_page", 0);
    reset(); sec[0].raw = 0xf00; sec[0].raw_size = 0x101; one("raw_over_page", 0);
    reset(); s.file_size = 0x1001; sec[0].raw = 0x1f00; sec[0].raw_size = 0x100; one("raw_second_page", 0);
    reset(); s.file_size = 0x1000; sec[0].raw = 0x1000; sec[0].raw_size = 1; one("raw_at_page", 0);
    ExitProcess(0);
}
