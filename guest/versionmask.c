/*
 * VerSetConditionMask・VerifyVersionInfoW (kernel32)。体験版 c02c の Inno Setup の子 trial.tmp は、
 * VerSetConditionMask(0, VER_MAJORVERSION, VER_GREATER_EQUAL) から条件の印を組み、VerifyVersionInfoW で OS の版を比べる。
 *
 * 種類の印 (一つずつ、組み合わせ、0、知らない印) と条件 (0・3・8・9) ごとの VerSetConditionMask の 64 ビットの値と、既に
 * 印のある値への上書きを書く。OSVERSIONINFOEXW の版・ビルド番号・サービスパック・製品の種類を変えて VerifyVersionInfoW の
 * 答えと最後のエラー (呼ぶ前に 1234) を書く。c02c の子は major・minor・サービスパックの major と minor を全部「以上」で
 * 比べる (種類の印 0x33) ので、その組と、major・minor だけの組、サービスパックの minor だけも書く。
 */
#include "out.h"

typedef struct {
    DWORD size;
    DWORD major;
    DWORD minor;
    DWORD build;
    DWORD platform;
    unsigned short csd[128];
    unsigned short sp_major;
    unsigned short sp_minor;
    unsigned short suite;
    unsigned char product;
    unsigned char reserved;
} INFOEXW;

IMPORT unsigned long long WINAPI VerSetConditionMask(unsigned long long mask, DWORD type, unsigned char condition);
IMPORT BOOL WINAPI VerifyVersionInfoW(INFOEXW *info, DWORD type, unsigned long long mask);

#define MARK 1234u
#define MINOR 0x1u
#define MAJOR 0x2u
#define BUILD 0x4u
#define PLATFORM 0x8u
#define SP_MINOR 0x10u
#define SP_MAJOR 0x20u
#define SUITE 0x40u
#define PRODUCT 0x80u
#define EQUAL 1u
#define GREATER_EQUAL 3u

static void put_mask(const char *name, unsigned long long value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put(":");
    put_hex((DWORD)value);
    put("\r\n");
}

static void set(const char *name, unsigned long long mask, DWORD type, unsigned char condition) {
    unsigned long long got;
    SetLastError(MARK);
    got = VerSetConditionMask(mask, type, condition);
    put(name);
    put(" error=");
    put_hex(GetLastError());
    put(" ");
    put_mask("mask", got);
}

static void fill(INFOEXW *info) {
    unsigned char *bytes = (unsigned char *)info;
    DWORD i;
    for (i = 0; i < sizeof *info; i++) {
        bytes[i] = 0;
    }
    info->size = sizeof *info;
}

static void verify(const char *name, INFOEXW *info, DWORD type, unsigned long long mask) {
    BOOL got;
    SetLastError(MARK);
    got = VerifyVersionInfoW(info, type, mask);
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static unsigned long long or_greater(void) {
    unsigned long long mask = VerSetConditionMask(0, MAJOR, GREATER_EQUAL);
    mask = VerSetConditionMask(mask, MINOR, GREATER_EQUAL);
    return VerSetConditionMask(mask, SP_MAJOR, GREATER_EQUAL);
}

static unsigned long long or_greater4(void) {
    return VerSetConditionMask(or_greater(), SP_MINOR, GREATER_EQUAL);
}

static void version4(const char *name, DWORD major, DWORD minor, unsigned short sp_major, unsigned short sp_minor) {
    INFOEXW info;
    fill(&info);
    info.major = major;
    info.minor = minor;
    info.sp_major = sp_major;
    info.sp_minor = sp_minor;
    verify(name, &info, MAJOR | MINOR | SP_MAJOR | SP_MINOR, or_greater4());
}

static void version2(const char *name, DWORD major, DWORD minor) {
    INFOEXW info;
    fill(&info);
    info.major = major;
    info.minor = minor;
    verify(name, &info, MAJOR | MINOR, VerSetConditionMask(VerSetConditionMask(0, MAJOR, GREATER_EQUAL), MINOR, GREATER_EQUAL));
}

static void version(const char *name, DWORD major, DWORD minor, unsigned short sp) {
    INFOEXW info;
    fill(&info);
    info.major = major;
    info.minor = minor;
    info.sp_major = sp;
    verify(name, &info, MAJOR | MINOR | SP_MAJOR, or_greater());
}

void entry(void) {
    INFOEXW info;
    DWORD bit;
    char name[16];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("versionmask: start\r\n");
    for (bit = 0; bit < 9; bit++) {
        name[0] = 'b';
        name[1] = 'i';
        name[2] = 't';
        name[3] = (char)('0' + bit);
        name[4] = 0;
        set(name, 0, 1u << bit, GREATER_EQUAL);
    }
    set("major.cond0", 0, MAJOR, 0);
    set("major.cond1", 0, MAJOR, EQUAL);
    set("major.cond7", 0, MAJOR, 7);
    set("major.cond8", 0, MAJOR, 8);
    set("major.cond9", 0, MAJOR, 9);
    set("type0", 0, 0, GREATER_EQUAL);
    set("minor_major", 0, MINOR | MAJOR, GREATER_EQUAL);
    set("all", 0, 0xFF, EQUAL);
    set("over", 0xFFFFFFFFFFFFFFFFull, MAJOR, EQUAL);
    set("keep", 0x8000000000000000ull, MAJOR, EQUAL);
    put_mask("or_greater", or_greater());
    version("v5.1", 5, 1, 0);
    version("v6.0", 6, 0, 0);
    version("v6.1", 6, 1, 0);
    version("v6.2", 6, 2, 0);
    version("v6.2sp1", 6, 2, 1);
    version("v6.3", 6, 3, 0);
    version("v10.0", 10, 0, 0);
    fill(&info);
    info.major = 6;
    verify("major.equal6", &info, MAJOR, VerSetConditionMask(0, MAJOR, EQUAL));
    info.major = 5;
    verify("major.equal5", &info, MAJOR, VerSetConditionMask(0, MAJOR, EQUAL));
    fill(&info);
    info.build = 9200;
    verify("build.ge9200", &info, BUILD, VerSetConditionMask(0, BUILD, GREATER_EQUAL));
    info.build = 9201;
    verify("build.ge9201", &info, BUILD, VerSetConditionMask(0, BUILD, GREATER_EQUAL));
    fill(&info);
    info.platform = 2;
    verify("platform.equal2", &info, PLATFORM, VerSetConditionMask(0, PLATFORM, EQUAL));
    fill(&info);
    info.major = 6;
    verify("type0", &info, 0, VerSetConditionMask(0, MAJOR, EQUAL));
    verify("mask0", &info, MAJOR, 0);
    info.size = 156;
    verify("size156", &info, MAJOR, VerSetConditionMask(0, MAJOR, EQUAL));
    put_mask("or_greater4", or_greater4());
    version4("q6.0.0.0", 6, 0, 0, 0);
    version4("q6.2.0.0", 6, 2, 0, 0);
    version4("q6.2.0.1", 6, 2, 0, 1);
    version4("q6.1.9.9", 6, 1, 9, 9);
    version4("q6.2.1.0", 6, 2, 1, 0);
    version4("q6.3.0.0", 6, 3, 0, 0);
    version4("q5.9.0.0", 5, 9, 0, 0);
    version2("m6.1", 6, 1);
    version2("m6.2", 6, 2);
    version2("m6.3", 6, 3);
    version2("m7.0", 7, 0);
    version2("m5.9", 5, 9);
    fill(&info);
    info.sp_minor = 0;
    verify("spminor0", &info, SP_MINOR, VerSetConditionMask(0, SP_MINOR, GREATER_EQUAL));
    info.sp_minor = 1;
    verify("spminor1", &info, SP_MINOR, VerSetConditionMask(0, SP_MINOR, GREATER_EQUAL));
    put("versionmask: end\r\n");
    ExitProcess(42);
}
