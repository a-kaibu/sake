/* ImageGetDigestStream の、再配置・資源の節・範囲の外の決まりの追加の実測。 */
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

static void failing(const char *what, DWORD at, DWORD value) {
    build(&s); imports(); word(at, value); run(what, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* 再配置の表の節の選び方と境目 */
    reset(); sec[2].vaddr = 0x6000; sec[2].vsize = 0x1000; sec[2].raw = 0xe00; sec[2].raw_size = 0x200; both("reloc_overlap_first");
    reset(); sec[0].vaddr = 0x2000; sec[1].vaddr = 0x2000; dir[4].rva = 0x2010; norsrc(); both("reloc_overlap_two");
    reset(); dir[4].rva = 0x4000; one("reloc_at_rsrc", 0);
    reset(); dir[4].rva = 0x5000; one("reloc_at_debug", 2);
    reset(); dir[4].size = 0x1000; one("reloc_long", 0);
    reset(); dir[4].rva = 0x61ff; dir[4].size = 0x20; one("reloc_straddle_end", 0);
    /* 資源の節と .debug */
    reset(); dir[2].rva = 0x5000; dir[2].size = 0x400; both("rsrc_in_debug_big");
    reset(); dir[2].rva = 0x5100; dir[2].size = 0x20; sec[4].vsize = 0x80; both("rsrc_in_debug_past_vsize");
    reset(); sec[2].vaddr = 0x4000; sec[2].vsize = 0x1000; sec[2].raw = 0xe00; sec[2].raw_size = 0x200; one("rsrc_overlap_raw", 0);
    reset(); sec[5].name = ".debug"; both("debug_holds_reloc");
    /* 範囲の外 */
    reset(); sec[1].raw = 0xf00; sec[1].raw_size = 0x101; one("second_over_page", 0);
    reset(); sec[5].raw = 0xf00; sec[5].raw_size = 0x101; one("imports_over_page", 0);
    reset(); sec[3].raw = 0xf00; sec[3].raw_size = 0x200; one("rsrc_over_page", 0);
    reset(); sec[4].raw = 0xf00; sec[4].raw_size = 0x200; one("debug_over_page", 0);
    reset(); s.file_size = 0x200; one("tiny_file", 0);
    reset(); s.lfanew = 0x1000; s.file_size = 0x1400; one("lfanew_far", 0);
    /* 取り込み */
    reset(); dir[6].index = 13; failing("ilt_nowhere", 0x640, 0x8800);
    reset(); dir[6].index = 13; failing("ilt_text", 0x640, 0x1000);
    reset(); dir[6].index = 13; failing("iat_nowhere_thunk", 0x650, 0x8800);
    reset(); failing("second_desc", 0x654, 0x9999);
    reset(); dir[1].rva = 0x6300; one("imports_past_vsize", 0);
    reset(); sec[5].vsize = 0x20; one("imports_past_small_vsize", 0);
    reset(); sec[5].vsize = 0; one("imports_zero_vsize", 0);
    reset(); dir[1].size = 1; one("imports_size_one", 0);
    reset(); dir[6].size = 0x4000; one("iat_long", 0);
    reset(); dir[6].rva = 0x6300; one("iat_past_vsize", 0);
    reset(); s.directories = 1; one("dirs1", 0);
    reset(); s.directories = 2; one("dirs2", 0);
    reset(); s.directories = 12; one("dirs12", 0);
    reset(); s.directories = 13; one("dirs13", 0);
    reset(); dir[2].rva = 0; dir[2].size = 0x100; sec[0].vaddr = 0; one("rsrc_rva_zero", 0);
    reset(); dir[2].rva = 0x4000; dir[2].size = 0xffffffffu; one("rsrc_size_wraps", 0);
    /* ハンドルと引数 */
    reset(); build(&s); imports();
    static const char NAME[] = "imagedigest.bin";
    HANDLE f = CreateFileA(NAME, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    DWORD done = 0;
    WriteFile(f, image, size, &done, NULL);
    SetLastError(0x5a5a5a5a);
    BOOL ok = ImageGetDigestStream(f, 0, NULL, NULL);
    put("nullsink "); hex((DWORD)ok, 1); put(" "); hex(GetLastError(), 8); put("\r\n");
    CloseHandle(f);
    SetLastError(0x5a5a5a5a);
    ok = ImageGetDigestStream(f, 0, sink, (void *)0x1234);
    put("closed "); hex((DWORD)ok, 1); put(" "); hex(GetLastError(), 8); put("\r\n");
    for (int i = 0; i < 2; i++) {
        f = CreateFileA(NAME, i ? GENERIC_WRITE : GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
        SetLastError(0x5a5a5a5a);
        calls = 0;
        ok = ImageGetDigestStream(f, 0, sink, (void *)0x1234);
        put(i ? "writeonly " : "readonly "); hex((DWORD)ok, 1); put(" "); hex(GetLastError(), 8); put("\r\n");
        CloseHandle(f);
    }
    ExitProcess(0);
}
