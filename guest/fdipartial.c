/* FDICopy を分かれた組の途中の書庫から呼ぶ (fdintPARTIAL_FILE) と、次の書庫に続くファイルを飛ばすとき。 */
#include "fdicopy.h"
#include "fdipartial_cabs.h"

#define PART_OF(name, cab) {name, cab, sizeof(cab)}

static const PART SET[] = {PART_OF("st1.cab", CAB_ST1), PART_OF("st2.cab", CAB_ST2), PART_OF("st4.cab", CAB_ST4), PART_OF("zp2.cab", CAB_ZP2)};

static void copy_from(const char *section, const char *first) {
    DWORD at = 0;
    do {
        cabinet_name[at] = first[at];
    } while (first[at++] != 0);
    run(section);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fdipartial: start\r\n");
    HMODULE cabinet = LoadLibraryA("cabinet.dll");
    create = (Create)GetProcAddress(cabinet, "FDICreate");
    copy = (Copy)GetProcAddress(cabinet, "FDICopy");
    handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
    defaults();
    for (DWORD at = 0; at < sizeof(SET) / sizeof(SET[0]); at++) {
        parts[at] = SET[at];
    }
    part_count = sizeof(SET) / sizeof(SET[0]);

    copy_from("middle", "st2.cab");
    copy_from("last", "st4.cab");
    copy_from("mixed", "zp2.cab");
    partial_answer = -1;
    copy_from("abort", "zp2.cab");
    partial_answer = 7;
    copy_from("other", "zp2.cab");
    partial_answer = 0;
    skip_mask = 0xffffffffu;
    copy_from("first.skipped", "st1.cab");
    put("fdipartial: end\r\n");
    ExitProcess(42);
}
