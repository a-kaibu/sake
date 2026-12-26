/* FDICopy が次の書庫を開いて読み続けるとき (fdintNEXT_CABINET)。組は makecab が詰めたもの (fdinext_cabs.h)。 */
#include "fdicopy.h"
#include "fdinext_cabs.h"

#define PART_OF(name, cab) {name, cab, sizeof(cab)}

static const PART ST[] = {PART_OF("st1.cab", CAB_ST1), PART_OF("st2.cab", CAB_ST2), PART_OF("st3.cab", CAB_ST3)};
static const PART ZP[] = {PART_OF("zp1.cab", CAB_ZP1), PART_OF("zp2.cab", CAB_ZP2)};
static const PART LZ[] = {PART_OF("lz1.cab", CAB_LZ1), PART_OF("lz2.cab", CAB_LZ2), PART_OF("lz3.cab", CAB_LZ3)};

static const PART QA[] = {PART_OF("qa1.cab", CAB_QA1), PART_OF("qa2.cab", CAB_QA2)};
static const PART QB[] = {PART_OF("qb1.cab", CAB_QB1), PART_OF("qb2.cab", CAB_QB2), PART_OF("qb3.cab", CAB_QB3)};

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
        PARTS(ST);
    }
    return 0;
}

/* 次の書庫を置く場所を書き換える。 */
static int elsewhere(NOTIFICATION *about) {
    const char *path = "d:\\other\\";
    DWORD at = 0;
    do {
        about->third[at] = path[at];
    } while (path[at++] != 0);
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
    put("fdinext: start\r\n");
    HMODULE cabinet = LoadLibraryA("cabinet.dll");
    create = (Create)GetProcAddress(cabinet, "FDICreate");
    copy = (Copy)GetProcAddress(cabinet, "FDICopy");
    Destroy destroy = (Destroy)GetProcAddress(cabinet, "FDIDestroy");
    fresh();
    defaults();

    PARTS(QA);
    copy_from("qa.all", "qa1.cab");
    skip_mask = 0x01;
    copy_from("qa.skip.first", "qa1.cab");
    skip_mask = 0x03;
    copy_from("qa.skip.two", "qa1.cab");
    skip_mask = 0x04;
    copy_from("qa.skip.split", "qa1.cab");
    skip_mask = 0;
    copy_from("qa.second", "qa2.cab");
    destroy(handle);

    fresh();
    PARTS(QB);
    copy_from("qb.first", "qb1.cab");
    copy_from("qb.second", "qb2.cab");
    skip_mask = 0x01;
    copy_from("qb.second.skip", "qb2.cab");
    skip_mask = 0;
    copy_from("qb.third", "qb3.cab");
    destroy(handle);

    fresh();
    PARTS(ST);
    copy_from("st.first", "st1.cab");
    skip_mask = 0x0f;
    copy_from("st.skip.most", "st1.cab");
    skip_mask = 0;
    start("st1.cab");
    give_up_after = 0;
    run("st.refuse");
    start("st1.cab");
    give_up_after = 1;
    run("st.refuse.second");
    start("st1.cab");
    next_cabinet = elsewhere;
    run("st.elsewhere");

    parts[1].name = "gone.cab";
    copy_from("st.missing", "st1.cab");
    PARTS(ST);
    parts[1].bytes = CAB_ST3;
    parts[1].size = sizeof(CAB_ST3);
    copy_from("st.wrong.index", "st1.cab");
    start("st1.cab");
    mend = 1;
    run("st.mended");
    PARTS(ST);
    parts[1].bytes = CAB_LZ2;
    parts[1].size = sizeof(CAB_LZ2);
    copy_from("st.wrong.set", "st1.cab");
    destroy(handle);

    fresh();
    PARTS(ZP);
    copy_from("zp.first", "zp1.cab");
    copy_from("zp.second", "zp2.cab");
    destroy(handle);

    fresh();
    PARTS(LZ);
    copy_from("lz.first", "lz1.cab");
    copy_from("lz.second", "lz2.cab");
    copy_from("lz.last", "lz3.cab");
    destroy(handle);
    put("fdinext: end\r\n");
    ExitProcess(42);
}
