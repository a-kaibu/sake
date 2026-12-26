/* FDICopy の LZX のまとまり。書庫は makecab が詰めたもの (fdilzx_cabs.h)。 */
#include "fdicopy.h"
#include "fdilzx_cabs.h"

static void place(const BYTE *cab, DWORD size) {
    for (DWORD at = 0; at < size; at++) {
        image[at] = cab[at];
    }
    image_size = size;
}

#define PLACE(cab) place(cab, sizeof(cab))

/* 初めのまとまりの typeCompress (36 + 6) と、初めの CFDATA の位置。 */
#define KIND_AT 42

static DWORD data_at(void) {
    return (DWORD)image[36] | (DWORD)image[37] << 8 | (DWORD)image[38] << 16 | (DWORD)image[39] << 24;
}

/* 初めの CFDATA の検査の数を消して、offset のバイトを value にする。 */
static void damage(DWORD offset, BYTE value) {
    DWORD block = data_at();
    set_long(block, 0);
    image[block + offset] = value;
}

static void fresh(void) {
    handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fdilzx: start\r\n");
    HMODULE cabinet = LoadLibraryA("cabinet.dll");
    create = (Create)GetProcAddress(cabinet, "FDICreate");
    copy = (Copy)GetProcAddress(cabinet, "FDICopy");
    Destroy destroy = (Destroy)GetProcAddress(cabinet, "FDIDestroy");
    fresh();

    defaults();
    PLACE(CAB_SMALL);
    run("small");
    run("small.again");
    PLACE(CAB_TINY);
    run("tiny");
    PLACE(CAB_SMALL);
    run("small.after");
    PLACE(CAB_NOISE);
    run("noise");
    defaults();
    build(SMALL_ZIP, 1, TWO, 2);
    run("zip.after");
    defaults();
    PLACE(CAB_LONG);
    run("long");
    PLACE(CAB_FRAMES);
    run("frames");
    destroy(handle);
    used = 0;
    fresh();
    PLACE(CAB_WIDE);
    run("wide");
    skip_mask = 0x07;
    run("wide.skip");
    defaults();
    destroy(handle);

    used = 0;
    fresh();
    PLACE(CAB_SMALL);
    image[KIND_AT + 1] = 14;
    run("window.14");
    image[KIND_AT + 1] = 22;
    run("window.22");
    image[KIND_AT + 1] = 0;
    run("window.0");
    image[KIND_AT + 1] = 21;
    run("window.wider");
    PLACE(CAB_SMALL);
    image[KIND_AT] = 0x13;
    run("kind.high.bits");

    PLACE(CAB_SMALL);
    damage(8, 0);
    run("first.byte");
    PLACE(CAB_SMALL);
    damage(9, 0xf0);
    run("block.type");
    PLACE(CAB_SMALL);
    damage(20, 0xff);
    run("tree");
    PLACE(CAB_SMALL);
    damage(7, 0);
    run("shorter");
    PLACE(CAB_SMALL);
    damage(7, 2);
    run("longer");
    PLACE(CAB_SMALL);
    damage(4, 10);
    run("cut.data");
    PLACE(CAB_SMALL);
    damage(4, 0);
    run("no.data");
    PLACE(CAB_SMALL);
    damage(7, 0x81);
    run("too.long.plain");
    /* 枠の終わりが一致の途中に来る大きさ。 */
    static const BYTE CUTS[] = {15, 16, 17, 18, 19, 20, 21, 27, 30, 50, 64};
    for (DWORD at = 0; at < sizeof(CUTS); at++) {
        PLACE(CAB_SMALL);
        damage(6, CUTS[at]);
        damage(7, 0);
        add_text("== cut at ");
        add_number(CUTS[at]);
        finish();
        run("cut.plain");
    }
    for (DWORD high = 0x80; high <= 0xc0; high += 0x08) {
        PLACE(CAB_SMALL);
        damage(5, (BYTE)high);
        add_text("== packed high ");
        add_number(high);
        finish();
        run("huge.packed");
    }
    destroy(handle);

    used = 0;
    for (DWORD allowed = 0; allowed < 9; allowed++) {
        used = 0;
        fresh();
        defaults();
        PLACE(CAB_SMALL);
        allocs_left = allowed;
        add_text("== allocs ");
        add_number(allowed);
        finish();
        if (handle != 0) {
            run("alloc.fails");
            allocs_left = 0xffffffffu;
            destroy(handle);
        }
    }
    put("fdilzx: end\r\n");
    ExitProcess(42);
}
