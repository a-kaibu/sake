/*
 * IWICImagingFactory::CreateComponentInfo の、画素の形式の情報 (IWICPixelFormatInfo2) の測定: 形式ごとの全てのメソッドの答えと、
 * 文字列と透過の型の部屋の大きさごとの答え、照会と参照の数、NULL の引数と知らない GUID の答えを書く。
 */
#include "wicfile.h"

typedef unsigned short WCHAR;

#define INFO_TYPE 3
#define INFO_CLSID 4
#define INFO_SIGNING 5
#define INFO_AUTHOR 6
#define INFO_VENDOR 7
#define INFO_VERSION 8
#define INFO_SPEC 9
#define INFO_NAME 10
#define INFO_FORMAT 11
#define INFO_CONTEXT 12
#define INFO_BITS 13
#define INFO_CHANNELS 14
#define INFO_MASK 15
#define INFO_CLEAR 16
#define INFO_NUMERIC 17

static const GUID IID_INFO = {0x23bc3f0a, 0x698b, 0x4357, {0x88, 0x6b, 0xf2, 0x4d, 0x50, 0x67, 0x13, 0x34}};
static const GUID IID_FORMAT_INFO = {0xe8eda601, 0x3d48, 0x431a, {0xab, 0x44, 0x69, 0x05, 0x9b, 0xe8, 0x8b, 0xbe}};
static const GUID IID_FORMAT_INFO2 = {0xa9db33a2, 0xaf5f, 0x43c7, {0xb6, 0x79, 0x74, 0xf5, 0x98, 0x4b, 0x5a, 0xa4}};
static const GUID IID_CODEC_INFO = {0xe87a44c4, 0xb76e, 0x4c47, {0x8b, 0x09, 0x29, 0x8e, 0xb1, 0x2a, 0x27, 0x14}};
/* 頭の違う形式。 */
static const GUID others[] = {
    {0x49ca140e, 0xcab6, 0x493b, {0x9d, 0xdf, 0x60, 0x18, 0x7c, 0x37, 0x53, 0x2a}},
    {0xa1182111, 0x186d, 0x4d42, {0xbc, 0x6a, 0x9c, 0x83, 0x03, 0xa8, 0xdf, 0xf9}},
    {0xe6cd0116, 0xeeba, 0x4161, {0xaa, 0x85, 0x27, 0xdd, 0x9f, 0xb3, 0xa8, 0x95}},
    {0xa5022b24, 0x7109, 0x443b, {0x99, 0x48, 0x25, 0xb6, 0xed, 0x8f, 0x39, 0xfd}},
    {0x1339f224, 0x6bfe, 0x4c3e, {0x93, 0x02, 0xe4, 0xf3, 0xa6, 0xd0, 0xca, 0x2a}},
    {0xa884022a, 0xaf13, 0x4c16, {0xb7, 0x46, 0x61, 0x9b, 0xf6, 0x18, 0xb8, 0x78}},
    {0x05ec7c2b, 0xf1e6, 0x4961, {0xad, 0x46, 0xe1, 0xcc, 0x81, 0x0a, 0x87, 0xd2}},
    {0xf5c7ad2d, 0x6a8d, 0x43dd, {0xa7, 0xa8, 0xa2, 0x99, 0x35, 0x26, 0x1a, 0xe9}},
    {0x837d6738, 0x208a, 0x43e0, {0x89, 0x95, 0x79, 0xab, 0x74, 0x40, 0x74, 0x02}},
    {0x356de33c, 0x54d2, 0x4a23, {0xbb, 0x04, 0x9b, 0x7b, 0xf9, 0xb1, 0xd4, 0x2d}},
    {0x4c9c9f45, 0x1d89, 0x4e31, {0x9b, 0xc7, 0x69, 0x34, 0x3a, 0x0d, 0xca, 0x69}},
    {0x3cc4a650, 0xa527, 0x4d37, {0xa9, 0x16, 0x31, 0x42, 0xc7, 0xeb, 0xed, 0xba}},
    {0xb8145053, 0x2116, 0x49f0, {0x88, 0x35, 0xed, 0x84, 0x4b, 0x20, 0x5c, 0x51}},
    {0x91b4db54, 0x2df9, 0x42f0, {0xb4, 0x49, 0x29, 0x09, 0xbb, 0x3d, 0xf8, 0x8e}},
    {0x9c215c5d, 0x1acc, 0x4f0e, {0xa4, 0xbc, 0x70, 0xfb, 0x3a, 0xe8, 0xfd, 0x28}},
    {0xff95ba6e, 0x11e0, 0x4263, {0xbb, 0x45, 0x01, 0x72, 0x1f, 0x34, 0x60, 0xa4}},
    {0x25238d72, 0xfcf9, 0x4522, {0xb5, 0x14, 0x55, 0x78, 0xe5, 0xad, 0x55, 0xe0}},
    {0x1562ff7c, 0xd352, 0x46f9, {0x97, 0x9e, 0x42, 0x97, 0x6b, 0x79, 0x22, 0x46}},
    {0xe605a384, 0xb468, 0x46ce, {0xbb, 0x2e, 0x36, 0xf1, 0x80, 0xe6, 0x43, 0x13}},
    {0x8c518e8e, 0xa4ec, 0x468b, {0xae, 0x70, 0xc9, 0xa3, 0x5a, 0x9c, 0x55, 0x30}},
    {0xe3fed78f, 0xe8db, 0x4acf, {0x84, 0xc1, 0xe9, 0x7f, 0x61, 0x36, 0xb3, 0x27}},
    {0xd98c6b95, 0x3efe, 0x47d6, {0xbb, 0x25, 0xeb, 0x17, 0x48, 0xab, 0x0c, 0xf1}},
    {0x00de6b9a, 0xc101, 0x434b, {0xb5, 0x02, 0xd0, 0x16, 0x5e, 0xe1, 0x12, 0x2c}},
    {0x58ad26c2, 0xc623, 0x4d9d, {0xb3, 0x20, 0x38, 0x7e, 0x49, 0xf8, 0xc4, 0x42}},
    {0x64c1024e, 0xc3cf, 0x4462, {0x80, 0x78, 0x88, 0xc2, 0xb1, 0x1c, 0x46, 0xd9}},
    {0x604a1bb5, 0x8c3c, 0x4b65, {0xb1, 0x1c, 0xbc, 0x0b, 0x8d, 0xd7, 0x5b, 0x7f}},
    {0x83b0c0e5, 0x0d2f, 0x4b1f, {0x9f, 0x35, 0x91, 0x55, 0x4c, 0x1f, 0xc0, 0x7a}},
    {0xb96f1fc7, 0xb30d, 0x4d66, {0xaa, 0x92, 0x4d, 0xfb, 0x8d, 0x8a, 0x0a, 0xe2}},
    {0xcacaf262, 0x9370, 0x4615, {0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a}},
};

static void text(const char *name, void *info, DWORD slot) {
    WCHAR chars[128];
    DWORD count = FILLED, i, full;
    fill(chars, 0xcc, sizeof chars);
    put(name);
    show("", CALL3(info, slot, 0, NULL, &count));
    line("    count", count);
    full = count;
    if (full == 0 || full > 100) {
        return;
    }
    show("    exact", CALL3(info, slot, full, chars, &count));
    put("    text=");
    for (i = 0; i < full && chars[i] != 0; i++) {
        put_byte((unsigned char)(chars[i] >> 8));
        put_byte((unsigned char)chars[i]);
    }
    put("\r\n");
    line("    after", chars[full]);
}

/* 部屋の大きさごとの文字列の答え。 */
static void rooms(const char *name, void *info, DWORD slot) {
    WCHAR chars[128];
    DWORD count = FILLED, full = 0, i;
    put(name);
    put("\r\n");
    CALL3(info, slot, 0, NULL, &full);
    for (i = 0; i < 6; i++) {
        DWORD size = i == 0 ? 0 : i == 1 ? 1 : i == 2 ? full - 1 : i == 3 ? full : i == 4 ? full + 1 : 100;
        count = FILLED;
        fill(chars, 0xcc, sizeof chars);
        line("  room", i);
        show("    text", CALL3(info, slot, size, chars, &count));
        line("    count", count);
        bytes("    chars", chars, 128);
    }
    count = FILLED;
    show("  text null", CALL3(info, slot, full, NULL, &count));
    line("    count", count);
    fill(chars, 0xcc, sizeof chars);
    show("  count null", CALL3(info, slot, full, chars, NULL));
    bytes("    chars", chars, 16);
    show("  both null", CALL3(info, slot, 0, NULL, NULL));
}

/* 色の文脈を持たない形式か。持つ形式の IWICColorContext は sake が作らないので、尋ねない。 */
static int colorless(const GUID *guid) {
    static const unsigned char last[] = {0x11, 0x12, 0x13, 0x18, 0x19, 0x1a, 0x1b, 0x1d, 0x1e, 0x22, 0x23, 0x24, 0x25, 0x28, 0x29, 0x2a, 0x2b, 0x30, 0x31, 0x32, 0x33, 0x36, 0x37, 0x38, 0x39, 0x3a, 0x3b, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42};
    static const DWORD first[] = {0x49ca140eu, 0xe6cd0116u, 0xa884022au, 0x356de33cu, 0x4c9c9f45u, 0xe3fed78fu, 0x00de6b9au, 0x58ad26c2u};
    DWORD i;
    for (i = 0; i < sizeof last; i++) {
        if (guid->data1 == 0x6fddc324u && guid->data4[7] == last[i]) {
            return 1;
        }
    }
    for (i = 0; i < sizeof first / sizeof *first; i++) {
        if (guid->data1 == first[i]) {
            return 1;
        }
    }
    return 0;
}

static void all(const GUID *guid) {
    void *info = FILL, *two = FILL, *context = FILL;
    DWORD value[4], channels = 0, i, n, size = 0;
    unsigned char mask[40];
    bytes("guid", guid, 16);
    if (show("  info", CALL2(wic, NEW_COMPONENT_INFO, guid, &info)) != 0) {
        line("    out", placed(info));
        return;
    }
    fill(value, 0xcc, 16);
    show("  type", CALL1(info, INFO_TYPE, value));
    line("    is", value[0]);
    fill(value, 0xcc, 16);
    show("  clsid", CALL1(info, INFO_CLSID, value));
    bytes("    is", value, 16);
    fill(value, 0xcc, 16);
    show("  signing", CALL1(info, INFO_SIGNING, value));
    line("    is", value[0]);
    text("  author", info, INFO_AUTHOR);
    fill(value, 0xcc, 16);
    show("  vendor", CALL1(info, INFO_VENDOR, value));
    bytes("    is", value, 16);
    text("  version", info, INFO_VERSION);
    text("  spec", info, INFO_SPEC);
    text("  name", info, INFO_NAME);
    if (show("  query", QUERY(info, &IID_FORMAT_INFO, &two)) == 0) {
        fill(value, 0xcc, 16);
        show("  format", CALL1(two, INFO_FORMAT, value));
        bytes("    is", value, 16);
        if (colorless(guid)) {
            show("  context", CALL1(two, INFO_CONTEXT, &context));
            line("    out", placed(context));
        }
        value[0] = FILLED;
        show("  bits", CALL1(two, INFO_BITS, value));
        line("    is", value[0]);
        show("  channels", CALL1(two, INFO_CHANNELS, &channels));
        line("    is", channels);
        for (i = 0; i <= channels; i++) {
            size = FILLED;
            line("  mask", i);
            show("    size", CALL4(two, INFO_MASK, i, 0, NULL, &size));
            line("      is", size);
            fill(mask, 0xcc, sizeof mask);
            n = size <= 32 ? size : 0;
            size = FILLED;
            show("    mask", CALL4(two, INFO_MASK, i, n, mask, &size));
            line("      size", size);
            bytes("      is", mask, 24);
        }
        RELEASE(two);
        SetLastError(MARK);
    }
    two = FILL;
    if (show("  query2", QUERY(info, &IID_FORMAT_INFO2, &two)) == 0) {
        value[0] = FILLED;
        show("  clear", CALL1(two, INFO_CLEAR, value));
        line("    is", value[0]);
        value[0] = FILLED;
        show("  numeric", CALL1(two, INFO_NUMERIC, value));
        line("    is", value[0]);
        RELEASE(two);
    }
    line("  release", RELEASE(info));
    SetLastError(MARK);
}

/* 一つの形式の、引数の書き方ごとの答え。 */
static void edges(const GUID *guid) {
    static const struct {
        const char *name;
        const GUID *iid;
    } faces[] = {{"info", &IID_INFO}, {"format info", &IID_FORMAT_INFO}, {"format info 2", &IID_FORMAT_INFO2}, {"codec info", &IID_CODEC_INFO}};
    void *info = FILL, *again = FILL, *two = NULL;
    unsigned char mask[16];
    DWORD i, size;
    bytes("edges", guid, 16);
    CALL2(wic, NEW_COMPONENT_INFO, guid, &info);
    line("  factory references", references(wic));
    CALL2(wic, NEW_COMPONENT_INFO, guid, &again);
    line("  same", info == again);
    RELEASE(again);
    ask("  faces", info);
    for (i = 0; i < 4; i++) {
        void *got = FILL;
        put("  ");
        put(faces[i].name);
        show("", QUERY(info, faces[i].iid, &got));
        line("    out", placed(got));
        line("    same", got == info);
        if (placed(got) == 1) {
            line("    references", references(info));
            RELEASE(got);
            SetLastError(MARK);
        }
    }
    rooms("  author", info, INFO_AUTHOR);
    rooms("  version", info, INFO_VERSION);
    rooms("  spec", info, INFO_SPEC);
    rooms("  name", info, INFO_NAME);
    show("  type null", CALL1(info, INFO_TYPE, NULL));
    show("  clsid null", CALL1(info, INFO_CLSID, NULL));
    show("  signing null", CALL1(info, INFO_SIGNING, NULL));
    show("  vendor null", CALL1(info, INFO_VENDOR, NULL));
    QUERY(info, &IID_FORMAT_INFO2, &two);
    QUERY(info, &IID_FORMAT_INFO, &again);
    line("  one face", two == again);
    RELEASE(again);
    SetLastError(MARK);
    show("  format null", CALL1(two, INFO_FORMAT, NULL));
    show("  context null", CALL1(two, INFO_CONTEXT, NULL));
    show("  bits null", CALL1(two, INFO_BITS, NULL));
    show("  channels null", CALL1(two, INFO_CHANNELS, NULL));
    show("  clear null", CALL1(two, INFO_CLEAR, NULL));
    show("  numeric null", CALL1(two, INFO_NUMERIC, NULL));
    show("  mask nothing", CALL4(two, INFO_MASK, 0, 0, NULL, NULL));
    size = FILLED;
    show("  mask null", CALL4(two, INFO_MASK, 0, 16, NULL, &size));
    line("    size", size);
    show("  mask past null", CALL4(two, INFO_MASK, 99, 0, NULL, NULL));
    for (i = 0; i < 10; i++) {
        fill(mask, 0xcc, sizeof mask);
        size = FILLED;
        line("  mask room", i);
        show("    mask", CALL4(two, INFO_MASK, 0, i, mask, &size));
        line("    size", size);
        bytes("    is", mask, 16);
        fill(mask, 0xcc, sizeof mask);
        show("    alone", CALL4(two, INFO_MASK, 0, i, mask, NULL));
        bytes("    is", mask, 16);
    }
    RELEASE(two);
    line("  release", RELEASE(info));
    SetLastError(MARK);
}

void entry(void) {
    static const GUID known = WIC_FORMAT(0);
    static const DWORD edged[] = {F_BGR24, F_GRAY8, F_IDX4, F_BGR565, F_RGBA64};
    GUID guid = known;
    void *info = FILL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    all(&formats[F_BGRA].guid);
    show("guid null", CALL2(wic, NEW_COMPONENT_INFO, NULL, &info));
    line("  out", placed(info));
    show("out null", CALL2(wic, NEW_COMPONENT_INFO, &guid, NULL));
    for (i = 0; i < 0x50; i++) {
        guid.data4[7] = (unsigned char)i;
        all(&guid);
    }
    for (i = 0; i < sizeof others / sizeof *others; i++) {
        all(&others[i]);
    }
    for (i = 0; i < sizeof edged / sizeof *edged; i++) {
        edges(&formats[edged[i]].guid);
    }
    RELEASE(wic);
    ExitProcess(42);
}
