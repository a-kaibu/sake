/* ImageGetDigestStream の、外す節と取り込みの決まりの実測。 */
#include "imagedigest.h"

static SECTION sec[8];
static DIRECTORY dir[8];
static SHAPE s;

static void reset(void) {
    for (int i = 0; i < COUNT(base_sections); i++) sec[i] = base_sections[i];
    for (int i = 0; i < COUNT(base_dirs); i++) dir[i] = base_dirs[i];
    s = base();
    s.sections = sec;
    s.dirs = dir;
}
/* base_dirs の並び: 0 export, 1 import, 2 resource, 3 cert(4), 4 reloc(5), 5 debug(6), 6 iat(12) */
static void two(const char *what) { shaped(what, &s, 0); shaped(what, &s, 1); shaped(what, &s, 2); shaped(what, &s, 3); }

static void imports2(int plus) {
    /* 記述子 3 つ、IAT は後ろの記述子ほど前に置く。 */
    DWORD w = plus ? 8 : 4;
    DWORD names = 0x6a0;
    DWORD desc[3] = {0x640, 0x654, 0x668};
    DWORD iat[3] = {0x740, 0x700, 0x6c0};
    DWORD count[3] = {2, 1, 3};
    for (int d = 0; d < 3; d++) {
        word(desc[d], 0x6080 + 0x10 * d); word(desc[d] + 4, 0x1111); word(desc[d] + 8, 0x2222);
        word(desc[d] + 12, 0x60a0); word(desc[d] + 16, iat[d] - 0x600 + 0x6000);
        for (DWORD i = 0; i <= count[d]; i++) {
            DWORD v = i == count[d] ? 0 : 0x60b0;
            word(iat[d] + i * w, v);
            if (plus) word(iat[d] + i * w + 4, 0);
        }
    }
    for (DWORD i = 0x67c; i < 0x690; i += 4) word(i, 0);
    for (DWORD i = 0; i < 16; i++) image[names + i] = (unsigned char)"KERNEL32.dll\0\0\0\0"[i];
    half(0x6b0, 0x55); for (DWORD i = 0; i < 12; i++) image[0x6b2 + i] = (unsigned char)"ExitProcess\0"[i];
}
static void shaped2(const char *what, int plus) { build(&s); imports2(plus); run(what, 0); }

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    /* 外す節が無い: 名前を替え、資源の表を空にする。 */
    reset(); sec[4].name = ".dbg"; dir[2].rva = 0; dir[2].size = 0; two("nostrip");
    reset(); dir[2].rva = 0; dir[2].size = 0; two("onlydebug");
    reset(); sec[4].name = ".dbg"; two("onlyrsrc");
    reset(); sec[4].name = ".DEBUG"; shaped("upper", &s, 0);
    reset(); sec[4].name = ".debug\0x"; shaped("debugx", &s, 0);
    /* 資源の表の位置と大きさ */
    reset(); dir[2].rva = 0x4040; dir[2].size = 0x80; shaped("rsrcmid", &s, 0);
    reset(); dir[2].size = 0x400; shaped("rsrcbig", &s, 0);
    reset(); dir[2].size = 0x200; shaped("rsrcall", &s, 0);
    reset(); dir[2].size = 0; shaped("rsrczero", &s, 0);
    reset(); dir[2].rva = 0x41f0; dir[2].size = 0x10; shaped("rsrctail", &s, 0);
    reset(); dir[2].rva = 0x4200; shaped("rsrcpast", &s, 0);
    reset(); dir[2].rva = 0x8800; shaped("rsrcnowhere", &s, 0);
    reset(); sec[3].vsize = 0x80; dir[2].rva = 0x4100; shaped("rsrcvsize", &s, 0);
    reset(); sec[3].raw_size = 0x80; shaped("rsrcraw80", &s, 0);
    reset(); dir[2].rva = 0x6000; dir[2].size = 0x40; two("rsrcreloc");
    reset(); dir[2].rva = 0x5000; two("rsrcdebug");
    reset(); dir[2].rva = 0x1000; shaped("rsrctext", &s, 0);
    /* 再配置の表 */
    reset(); dir[4].size = 0; shaped("relocsize0", &s, 0);
    reset(); dir[4].rva = 0x8800; shaped("relocnowhere", &s, 0);
    reset(); dir[4].rva = 0x1010; shaped("reloctext", &s, 0);
    reset(); dir[4].rva = 0x4010; shaped("relocrsrc", &s, 0);
    reset(); dir[4].rva = 0x5010; shaped("relocdebug", &s, 0); shaped("relocdebug", &s, 1);
    reset(); sec[5].name = ".reloc"; dir[4].rva = 0; dir[4].size = 0; shaped("relocname", &s, 0);
    /* 取り込み */
    reset(); dir[6].size = 0; shaped("iat0", &s, 0);
    reset(); dir[6].rva = 0; shaped("iatrva0", &s, 0);
    reset(); dir[6].rva = 0x8800; shaped("iatnowhere", &s, 0);
    reset(); dir[6].rva = 0x6041; dir[6].size = 9; shaped("iatoverdesc", &s, 0);
    reset(); dir[6].rva = 0x1010; shaped("iattext", &s, 0);
    reset(); dir[1].size = 0; shaped("imp0", &s, 0);
    reset(); dir[1].rva = 0; shaped("imprva0", &s, 0);
    reset(); dir[1].rva = 0x8800; shaped("impnowhere", &s, 0);
    reset(); dir[6].index = 13; shaped2("noiat3", 0);
    reset(); dir[6].index = 13; dir[1].size = 0x14; shaped2("noiat3short", 0);
    reset(); shaped2("iat3", 0);
    reset(); dir[6].index = 13; s.plus = 1; s.optional = 240; shaped2("plusnoiat", 1);
    reset(); dir[6].index = 13; build(&s); imports(); word(0x650, 0); run("nothunk", 0);
    reset(); dir[6].index = 13; build(&s); imports(); word(0x650, 0x9999); run("thunknowhere", 0);
    reset(); dir[6].index = 13; build(&s); imports(); word(0x640, 0); run("noilt", 0);
    reset(); dir[6].index = 13; build(&s); imports(); word(0x64c, 0); run("noname", 0);
    /* 節の並び */
    reset(); sec[0].raw = 0; sec[0].raw_size = 0x80; shaped("rawzero", &s, 0);
    reset(); sec[0].raw_size = 0x10000; shaped("rawhuge", &s, 0);
    reset(); sec[0].raw = 0x100000; shaped("rawfar", &s, 0);
    reset(); sec[1].raw = 0x800; shaped("rawsame", &s, 0);
    reset(); s.nsections = 1; shaped("one", &s, 0);
    ExitProcess(0);
}
