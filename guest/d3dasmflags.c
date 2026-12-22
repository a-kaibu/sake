/*
 * D3DDisassemble の、旗と行の形を確かめる: 番号・位置・色・字下げ・付録の資料・版と、断る引数。
 */
#include "d3dasm.h"

static const DWORD FLAGS[] = {0, 1, 2, 4, 5, 0x10, 0x20, 0x21, 0x24, 0x25, 0x40, 0x41, 0x44, 0x60, 0x64, 0x65, 0x80, 0x81, 0xc0, 0xc1, 0xf7, 8, 0x100, 0x80000000u};
static const DWORD VERSIONS[] = {0x40, 0x41, 0x50, 0x51, 0x10040, 0x20050, 0x30050, 0x40050, 0x50050, 0xf0f0, 0x60000, 0x10000000, 0xffff0200};

/* 種類 `kind` の付録の資料。 */
static void data(DWORD kind, const DWORD *words, DWORD count) {
    DWORD i;
    word(0x35 | kind << 11);
    word(count + 2);
    for (i = 0; i < count; i++) {
        word(words[i]);
    }
}

/* 枝分かれ・繰り返し・宣言・色の付く引数の全部を持つ本体。 */
static void program(void) {
    static const DWORD NOTE[] = {0x6c6c6568, 0x3c206f, 0x3e}, TABLE[] = {0x3f800000, 1, 0, 0xffffffff, 0x40000000, 2, 3, 4, 5};
    static const DWORD TEMPS[] = {2}, BUFFER[] = {0x208e46, 1, 4}, TEXTURE[] = {0x107000, 0, 0x5555}, VIEW[] = {0x11e000, 0, 0x4444};
    static const DWORD ONE[] = {0x10000a, 1}, MOVE[] = {0x1000f2, 0, 0x80100e46, 0x4041, 1}, LITERAL[] = {0x1000f2, 0, 0x4e46, 0x3f800000, 0, 1, 2}, SINGLE[] = {0x100012, 0, 0x4001, 5}, CASE[] = {0x4001, 3};
    static const DWORD SAMPLE[] = {0x800000c2, 0x155543, 0x1000f2, 0, 0x101046, 1, 0x107e46, 0, 0x106000, 0};
    begin(0x50);
    emit(0x6a | 1u << 11, NULL, 0);
    data(3, TABLE, 9);
    emit(0x58 | 3u << 11, TEXTURE, 3);
    emit(0x9c | 3u << 11 | 1u << 16, VIEW, 3);
    emit(0x59, BUFFER, 3);
    emit(0x68, TEMPS, 1);
    data(0, NOTE, 3);
    emit(0x1f, ONE, 2);
    emit(0x36 | 1u << 13 | 5u << 19, MOVE, 5);
    emit(0x12, NULL, 0);
    emit(0x30, NULL, 0);
    emit(0x03 | 1u << 18, ONE, 2);
    emit(0x36, LITERAL, 7);
    emit(0x16, NULL, 0);
    emit(0x15, NULL, 0);
    emit(0x4c, ONE, 2);
    emit(0x06, CASE, 2);
    emit(0x36, SINGLE, 4);
    emit(0x02, NULL, 0);
    emit(0x0a, NULL, 0);
    emit(0x17, NULL, 0);
    data(4, NOTE, 3);
    data(2, NOTE, 3);
    emit(0x45 | 0x80000000u, SAMPLE, 10);
    emit(0xbe | 0xf << 11, NULL, 0);
    emit(0x3d | 1u << 11, MOVE, 5);
    emit(0x72, NULL, 0);
    emit(0x15, NULL, 0);
    emit(0x3e, NULL, 0);
}

void entry(void) {
    DWORD i, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < COUNT_OF(FLAGS); i++) {
        program();
        show_code("flags", FLAGS[i]);
    }
    for (i = 0; i < COUNT_OF(VERSIONS); i++) {
        begin(VERSIONS[i]);
        emit(0x3e, NULL, 0);
        show_code("version", 0);
    }
    begin(0x50);
    emit(0x3e, NULL, 0);
    size = finish();
    show("comments", box, size, 0, "hello\nworld");
    show("comments", box, size, 1, "<b>");
    show("comments", box, size, 0x40, "gone");
    show("null", NULL, size, 0, NULL);
    show("empty", box, 0, 0, NULL);
    show("short", box, size - 1, 0, NULL);
    show("head", box, 31, 0, NULL);
    show("long", box, size + 4, 0, NULL);
    put("no blob ");
    put_hex(D3DDisassemble(box, size, 0, NULL, NULL));
    put(" ");
    put_hex(D3DDisassemble(box, size, 8, NULL, NULL));
    put(" ");
    put_hex(D3DDisassemble(NULL, size, 0, NULL, NULL));
    put("\n");
    box[1] ^= 1;
    show("checksum", box, size, 0, NULL);
    show("checksum flags", box, size, 8, NULL);
    box[1] ^= 1;
    box[0] ^= 1;
    show("tag", box, size, 0, NULL);
    ExitProcess(0);
}
