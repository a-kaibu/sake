/* ImageGetDigestStream の実測。 */
#include "imagedigest.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SHAPE s = base();
    static const DWORD levels[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 0xc, 0xf, 0x10, 0x80000000u, 0xffffffffu};
    for (int i = 0; i < COUNT(levels); i++) shaped("base", &s, levels[i]);
    {
        SHAPE t = base(); t.plus = 1; t.optional = 240;
        shaped("plus", &t, 0); shaped("plus", &t, 7);
    }
    {
        SHAPE t = base(); t.directories = 4; shaped("dirs4", &t, 0); shaped("dirs4", &t, 7);
        t.directories = 5; shaped("dirs5", &t, 0);
        t.directories = 0; shaped("dirs0", &t, 0);
        t = base(); t.optional = 128; shaped("opt128", &t, 0);
        t = base(); t.optional = 256; shaped("opt256", &t, 0);
        t = base(); t.lfanew = 0x40; shaped("lfanew40", &t, 0);
        t = base(); t.nsections = 0; shaped("nosections", &t, 0);
        t = base(); t.ndirs = 0; shaped("nodirs", &t, 0); shaped("nodirs", &t, 7);
        t = base(); t.file_size = 0xf00; shaped("nocert", &t, 0);
        t = base(); t.file_size = 0xd00; shaped("cutdebug", &t, 0); shaped("cutdebug", &t, 1);
        t = base(); t.file_size = 0x900; shaped("cutdata", &t, 0);
        t = base(); t.file_size = 0x500; shaped("cuttext", &t, 0);
        t = base(); t.file_size = 0x300; shaped("cutheader", &t, 0);
        t = base(); t.file_size = 0xa0; shaped("cutnt", &t, 0);
        t = base(); t.file_size = 0x20; shaped("cutdos", &t, 0);
        t = base(); t.file_size = 0; shaped("empty", &t, 0);
    }
    {
        static SECTION odd[] = {
            {".text", 0x401, 0x1ff, 0x800, 0x1000, CODE},
            {".data", 0x600, 0x200, 0, 0x2000, DATA},
            {".rsrcx", 0xa00, 0x200, 0x200, 0x4000, RO},
            {".debug$", 0xc00, 0x200, 0x200, 0x5000, RO},
            {".zero", 0x800, 0, 0x200, 0x7000, DATA},
            {".noraw", 0, 0x100, 0x200, 0x8000, DATA},
            {".same", 0x600, 0x200, 0x200, 0x9000, DATA},
        };
        SHAPE t = base(); t.sections = odd; t.nsections = COUNT(odd);
        for (DWORD level = 0; level < 8; level++) shaped("odd", &t, level);
    }
    {
        SHAPE t = base();
        for (stop_at = 1; stop_at <= 4; stop_at++) { stop_error = 0; shaped("stop", &t, 0); stop_error = 0x1234; shaped("stopset", &t, 0); }
        stop_at = 100; shaped("nostop", &t, 0); stop_at = 0;
    }
    {
        build(&s); image[0] = 'X'; run("notmz", 0);
        build(&s); image[0x80] = 'X'; run("notpe", 0);
        build(&s); half(opt_at, 0x107); run("magic107", 0);
        build(&s); word(0x3c, 0xfffffff0u); run("farpe", 0);
        build(&s); image[opt_at + 2] = 2; image[opt_at + 3] = 0; run("linker2", 0);
    }
    ExitProcess(0);
}
