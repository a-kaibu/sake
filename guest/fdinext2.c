/* FDICopy が次の書庫を開いて読み続けるとき (fdintNEXT_CABINET)。圧縮なしと LZX の成功と、次の書庫が壊れているとき。組は makecab が詰めたもの (fdinext2_cabs.h)。 */
#include "fdicopy.h"
#include "fdinext2_cabs.h"

#define PART_OF(name, cab) {name, cab, sizeof(cab)}

static const PART SB[] = {PART_OF("sb1.cab", CAB_SB1), PART_OF("sb2.cab", CAB_SB2)};
static const PART LB[] = {PART_OF("lb1.cab", CAB_LB1), PART_OF("lb2.cab", CAB_LB2), PART_OF("lb3.cab", CAB_LB3)};
static const PART LX[] = {PART_OF("lx1.cab", CAB_LX1), PART_OF("lx2.cab", CAB_LX2), PART_OF("lx3.cab", CAB_LX3)};
static const PART MZ[] = {PART_OF("mz1.cab", CAB_MZ1), PART_OF("mz2.cab", CAB_MZ2), PART_OF("mz3.cab", CAB_MZ3)};

/* 次の書庫の代わりに置く、書庫でないもの・版の違うもの・途中で切れたもの。 */
static BYTE broken[sizeof(CAB_SB2)];

static void damage(DWORD size, DWORD at, BYTE value) {
    for (DWORD i = 0; i < sizeof(CAB_SB2); i++) {
        broken[i] = CAB_SB2[i];
    }
    if (at < size) {
        broken[at] = value;
    }
    parts[1].bytes = broken;
    parts[1].size = size;
}

static void take_parts(const PART *from, DWORD count) {
    for (DWORD at = 0; at < count; at++) {
        parts[at] = from[at];
    }
    part_count = count;
}

#define PARTS(set) take_parts(set, sizeof(set) / sizeof(set[0]))

static DWORD asked;
static DWORD give_up_after;
static int mend;

/* 知らせの度に 0 を返し、give_up_after 回目からは中止する。mend なら誤りの知らせで組を直す。 */
static int next(NOTIFICATION *about) {
    if (asked++ >= give_up_after) {
        return -1;
    }
    if (mend && about->error != 0) {
        PARTS(SB);
    }
    return 0;
}

static void start(const char *first) {
    DWORD at = 0;
    do {
        cabinet_name[at] = first[at];
    } while (first[at++] != 0);
    asked = 0;
    give_up_after = 6;
    mend = 0;
    next_cabinet = next;
}

static void fresh(void) {
    used = 0;
    handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
}

static void copy_from(const char *section, const char *first) {
    start(first);
    run(section);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fdinext2: start\r\n");
    HMODULE cabinet = LoadLibraryA("cabinet.dll");
    create = (Create)GetProcAddress(cabinet, "FDICreate");
    copy = (Copy)GetProcAddress(cabinet, "FDICopy");
    Destroy destroy = (Destroy)GetProcAddress(cabinet, "FDIDestroy");
    fresh();
    defaults();

    PARTS(SB);
    copy_from("sb.all", "sb1.cab");
    skip_mask = 0x03;
    copy_from("sb.skip.two", "sb1.cab");
    skip_mask = 0;
    copy_from("sb.second", "sb2.cab");
    damage(sizeof(CAB_SB2), 0, 0);
    copy_from("sb.garbage", "sb1.cab");
    PARTS(SB);
    damage(sizeof(CAB_SB2), 25, 2);
    copy_from("sb.version", "sb1.cab");
    PARTS(SB);
    damage(40, sizeof(CAB_SB2), 0);
    copy_from("sb.short", "sb1.cab");
    PARTS(SB);
    damage(1500, sizeof(CAB_SB2), 0);
    copy_from("sb.cut", "sb1.cab");
    destroy(handle);

    fresh();
    PARTS(LB);
    copy_from("lb.all", "lb1.cab");
    skip_mask = 0x03;
    copy_from("lb.skip.two", "lb1.cab");
    skip_mask = 0x04;
    copy_from("lb.skip.last", "lb1.cab");
    skip_mask = 0;
    copy_from("lb.second", "lb2.cab");
    copy_from("lb.third", "lb3.cab");
    destroy(handle);

    fresh();
    PARTS(LX);
    copy_from("lx.all", "lx1.cab");
    destroy(handle);

    fresh();
    PARTS(MZ);
    copy_from("mz.all", "mz1.cab");
    copy_from("mz.second", "mz2.cab");
    destroy(handle);
    put("fdinext2: end\r\n");
    ExitProcess(42);
}
