/*
 * Direct3D 11.3 の CreateUnorderedAccessView1 と、その物の GetDesc・GetDesc1・QueryInterface を確かめるゲスト。
 */
#include "d3d11.h"

enum { VIEW_DESC1 = VIEW_DESC + 1 };

typedef DWORD(WINAPI *MAKE_VIEW1)(void *device, void *resource, const void *desc, void **out);

static DWORD device_before;

static const IID UAV1 = {0x7b3b6153, 0xa886, 0x4544, {0xab, 0x37, 0x65, 0x37, 0xc8, 0x50, 0x04, 0x03}};

static void counts(void *made) {
    put_value("count", count(made));
    put_value("device", count(device) - device_before);
}

static void drop(void *made) {
    put_value("release", SLOT(COUNT, made, RELEASE)(made));
    put_value("device", count(device) - device_before);
}

/* 見え方の説明の共用体のうち、次元ごとに使う語 (最初の語からのビット)。`later` は版1の面の番号の語を足す。使わない語を装置は書かないので、書き出さない。 */
static void described(void *made, DWORD slot, DWORD words, DWORD srv, DWORD later) {
    static const DWORD SRV[] = {0x3, 0xF, 0xF, 0x3F, 0xF, 0x3F, 0x3, 0xF, 0xF, 0xF, 0x3F, 0x1F};
    static const DWORD TARGET[] = {0x3, 0xF, 0x7, 0x1F, 0x7, 0x1F, 0x3, 0xF, 0x1F};
    DWORD desc[16], mask, i;
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, made, slot)(made, desc);
    mask = srv ? SRV[desc[1]] : TARGET[desc[1]];
    if (later && (desc[1] == 4 || desc[1] == 5)) {
        mask |= mask + 1;
    }
    for (i = 0; i < words; i++) {
        desc[i] = mask >> i & 1 ? desc[i] : 0;
    }
    put_words(desc, words + 1);
}

static void queried(const char *name, void *made, const IID *iid) {
    void *got = (void *)0x11;
    DWORD answer = SLOT(QUERY, made, QUERY_INTERFACE)(made, iid, &got);
    put(" ");
    put(name);
    put_value("hr", answer);
    if (answer == 0) {
        put_value("same", got == made);
        SLOT(COUNT, got, RELEASE)(got);
    } else {
        put_value("null", got == NULL);
    }
}

/* 版1の順番の無い見え方の GetDesc・GetDesc1 の、次元ごとに装置が書く語。 */
static void unordered(void *made, DWORD slot, DWORD words, DWORD later) {
    static const DWORD MASKS[] = {0x3, 0x1F, 0x7, 0x1F, 0x7, 0x1F, 0x3, 0x3, 0x1F};
    DWORD desc[16], mask, i;
    fill(desc, sizeof desc, 0xCC);
    SLOT(DESC, made, slot)(made, desc);
    mask = desc[1] < 9 ? MASKS[desc[1]] : 0x3;
    if (later && (desc[1] == 4 || desc[1] == 5)) {
        mask |= mask + 1;
    }
    for (i = 0; i < words; i++) {
        desc[i] = mask >> i & 1 ? desc[i] : 0;
    }
    put_words(desc, words + 1);
}

static void view(const char *name, void *resource, const DWORD *desc) {
    void *made = (void *)0x11;
    DWORD answer;
    SetLastError(1234u);
    answer = SLOT(MAKE_VIEW1, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW1)(device, resource, desc, &made);
    put(name);
    put_value("hr", answer);
    put_value("error", GetLastError());
    if (answer != 0) {
        put_value("out", (DWORD)made);
        done();
        return;
    }
    counts(made);
    unordered(made, VIEW_DESC, 5, 0);
    unordered(made, VIEW_DESC1, 6, 1);
    queried("later", made, &UAV1);
    drop(made);
    done();
}

static void texture(void *made) {
    DWORD dimension, plane;
    view("null", made, NULL);
    for (dimension = 0; dimension < 12; dimension++) {
        DWORD desc[6] = {0x1C, dimension, 0, 0, 1, 0};
        put_value("dimension", dimension);
        put(" ");
        view("any", made, desc);
    }
    for (plane = 0; plane < 3; plane++) {
        /* 2D の一枚は 段・面、枚の並びは 段・最初の枚・枚の数・面。 */
        DWORD flat[6] = {0x1C, 4, 0, plane, 0, 0}, array[6] = {0x1C, 5, 0, 1, 2, plane};
        put_value("plane", plane);
        put(" ");
        view("flat", made, flat);
        put_value("plane", plane);
        put(" ");
        view("array", made, array);
    }
}

void entry(void) {
    static const DWORD SINGLE[12] = {8, 8, 1, 1, 0x1C, 1, 0, USAGE_DEFAULT, 0x80, 0, 0, 0};
    static const DWORD LAYERS[12] = {8, 8, 2, 3, 0x1C, 1, 0, USAGE_DEFAULT, 0x80, 0, 0, 0};
    static const DWORD BLOCK[10] = {4, 4, 4, 2, 0x1C, USAGE_DEFAULT, 0x80, 0, 0, 0};
    static const DWORD TYPED[6] = {64, USAGE_DEFAULT, 0x80, 0, 0, 0}, STRUCTURED[6] = {64, USAGE_DEFAULT, 0x80, 0, 0x40, 8};
    static const DWORD ELEMENTS[6] = {0x2A, 1, 2, 4, 0, 0}, APPEND[6] = {0, 1, 0, 8, 2, 0};
    void *single = NULL, *layers = NULL, *block = NULL, *typed = NULL, *structured = NULL, *old = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d11uav1: start\r\n");
    open_device();
    device_before = count(device);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, SINGLE, NULL, &single);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_2D1)(device, LAYERS, NULL, &layers);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_TEXTURE_3D1)(device, BLOCK, NULL, &block);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, TYPED, NULL, &typed);
    SLOT(MAKE_DATA, device, DEVICE3_CREATE_BUFFER)(device, STRUCTURED, NULL, &structured);
    put("single\r\n");
    texture(single);
    put("layers\r\n");
    texture(layers);
    put("block\r\n");
    texture(block);
    view("typed", typed, ELEMENTS);
    view("typed.null", typed, NULL);
    view("structured.null", structured, NULL);
    view("structured.append", structured, APPEND);
    put("out");
    put_value("out", SLOT(MAKE_VIEW1, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW1)(device, single, NULL, NULL));
    put_value("resource", SLOT(MAKE_VIEW1, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW1)(device, NULL, NULL, NULL));
    done();
    SLOT(MAKE_VIEW, device, DEVICE3_CREATE_UNORDERED_ACCESS_VIEW)(device, layers, NULL, &old);
    put("older");
    queried("later", old, &UAV1);
    unordered(old, VIEW_DESC1, 6, 1);
    drop(old);
    done();
    put("d3d11uav1: end\r\n");
    ExitProcess(42);
}
