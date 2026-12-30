/*
 * imagehlp の CheckSumMappedFile (実行ファイルの検査和)。
 *
 * 各行は、答え (NULL は 0、渡した所からの隔たりは `+<値>`)、変わった最後のエラー (`!<値>`)、見出しの検査和と計算した検査和 (先に 0x5A5A5A5A)。
 * - plain.<字>.<長さ>: 同じバイトの並び。count.<長さ>: 1 から増えるバイトの並びの、長さ 0 から 0x28。odd.<ずれ>: 2 の倍数でない番地。
 * - head.*: 実行ファイルの見出し。欄を一つずつ変える。field.<値>: 検査和の欄の値。cut.<長さ>: 途中で切れた見出し。
 */
#include "row.h"

IMPORT void *WINAPI CheckSumMappedFile(void *base, DWORD length, DWORD *header, DWORD *sum);

static unsigned char bytes[0x400];

static void row_of(unsigned char *base, DWORD length) {
    DWORD header = 0x5A5A5A5Au, sum = 0x5A5A5A5Au, error;
    unsigned char *got;
    SetLastError(MARK);
    got = CheckSumMappedFile(base, length, &header, &sum);
    error = GetLastError();
    add('=');
    if (got != NULL) {
        add('+');
        add_number((DWORD)(got - base));
    } else {
        add('0');
    }
    add_error(error);
    add(' ');
    add_number(header);
    add(' ');
    add_number(sum);
    finish();
}

static void fill(unsigned char unit) {
    DWORD at;
    for (at = 0; at < sizeof(bytes); at++) {
        bytes[at] = unit;
    }
}

static void plain(unsigned char unit, DWORD length) {
    fill(unit);
    add_text("plain.");
    add_number(unit);
    add('.');
    add_number(length);
    row_of(bytes, length);
}

static void put32(DWORD at, DWORD value) {
    *(DWORD *)(bytes + at) = value;
}

/* 見出しの所 `at` に、種類 `magic` の実行ファイルの見出しを置く。検査和の欄は `sum`。 */
static void image(DWORD at, DWORD magic, DWORD sum) {
    DWORD place;
    for (place = 0; place < sizeof(bytes); place++) {
        bytes[place] = (unsigned char)(place * 7);
    }
    put32(0, 0x00905A4D);
    put32(0x3C, at);
    put32(at, 0x00004550);
    put32(at + 4, 0x0003014C);
    put32(at + 20, 0x010F00E0);
    put32(at + 24, magic);
    put32(at + 88, sum);
}

static void named(const char *label, DWORD length) {
    add_text(label);
    row_of(bytes, length);
}

static void numbered(const char *label, DWORD number, DWORD length) {
    add_text(label);
    add_number(number);
    row_of(bytes, length);
}

void entry(void) {
    static const DWORD SUMS[] = {0, 1, 0xFFFF, 0x10000, 0x12345678, 0xFFFFFFFF, 0x0000F00D, 0xF00D0000};
    static const DWORD CUTS[] = {1, 2, 0x3F, 0x40, 0x41, 0x83, 0x84, 0x85, 0x98, 0x178, 0x179, 0x3FF};
    DWORD at, sum, header;
    unsigned char *got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("checksum: start\r\n");
    plain(0x11, 20);
    plain(0x22, 20);
    plain(0x22, 10);
    plain(0x22, 11);
    plain(0xFF, 0x400);
    plain(0xFF, 0x3FF);
    plain(0, 0x400);
    for (at = 0; at < sizeof(bytes); at++) {
        bytes[at] = (unsigned char)(at + 1);
    }
    for (at = 0; at <= 0x28; at++) {
        numbered("count.", at, at);
    }
    for (at = 1; at < 4; at++) {
        add_text("odd.");
        add_number(at);
        row_of(bytes + at, 0x21);
    }

    image(0x80, 0x10B, 0x1234);
    named("head.32", 0x400);
    named("head.32.odd", 0x3FF);
    image(0x80, 0x20B, 0x1234);
    named("head.64", 0x400);
    image(0x80, 0x107, 0x1234);
    named("head.rom", 0x400);
    image(0x80, 0, 0x1234);
    named("head.magic", 0x400);
    image(0x80, 0x10B, 0x1234);
    bytes[0] = 'Z';
    named("head.dos", 0x400);
    image(0x80, 0x10B, 0x1234);
    bytes[0x80] = 'Q';
    named("head.pe", 0x400);
    image(0x82, 0x10B, 0x1234);
    named("head.at.82", 0x400);
    image(0x81, 0x10B, 0x1234);
    named("head.at.81", 0x400);
    image(0x40, 0x10B, 0x1234);
    named("head.at.40", 0x400);
    image(0x80, 0x10B, 0x1234);
    put32(0x3C, 0x10000);
    named("head.beyond", 0x400);
    put32(0x3C, 0xFFFFFFF0u);
    named("head.negative", 0x400);
    put32(0x3C, 0);
    named("head.zero", 0x400);
    for (at = 0; at < sizeof(SUMS) / sizeof(SUMS[0]); at++) {
        image(0x80, 0x10B, SUMS[at]);
        numbered("field.", SUMS[at], 0x400);
    }
    image(0x80, 0x10B, 0x1234);
    for (at = 0; at < sizeof(CUTS) / sizeof(CUTS[0]); at++) {
        numbered("cut.", CUTS[at], CUTS[at]);
    }

    header = sum = 0x5A5A5A5Au;
    SetLastError(MARK);
    got = CheckSumMappedFile(NULL, 0x10, &header, &sum);
    add_text("null.base=");
    add_number((DWORD)(__UINTPTR_TYPE__)got);
    add_error(GetLastError());
    add(' ');
    add_number(header);
    add(' ');
    add_number(sum);
    finish();
    put("checksum: end\r\n");
    ExitProcess(42);
}
