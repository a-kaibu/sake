/*
 * mmio の入れ物と手続きのやりとりの縦断シナリオ (winmm の mmioOpenA・mmioRead・mmioWrite・mmioSeek・mmioFlush・mmioSetBuffer・mmioSetInfo・
 * mmioAdvance・mmioDescend・mmioAscend・mmioCreateChunk・mmioClose と、呼び手の手続き)。
 *
 * 書くもの: 入れ物の境の前後の長さで、手続きに届く知らせの順と引数 (番地は入れ物・呼び手の変数・塊の欄のどれかの差) と、その時の MMIOINFO の
 * 位置の欄、呼び出しの後の欄。手続きが失敗したとき、足りない数を返したとき、MMIOINFO の位置を進めないときも。
 */
#include "mmiostep.h"

static void reading(void) {
    open("less", ROOM, MMIO_READ);
    read("less.15", 15);
    read("less.1", 1);
    read("less.0", 0);
    read("less.2", 2);
    read("less.14", 14);
    close("less.close", 0);
    open("same", ROOM, MMIO_READ);
    read("same.16", 16);
    read("same.17", 17);
    read("same.4", 4);
    read("same.12", 12);
    read("same.28", 28);
    read("same.4b", 4);
    read("same.29", 29);
    close("same.close", 0);
    open("tail", ROOM, MMIO_READ);
    seek("tail.seek", 190, 0);
    read("tail.4", 4);
    read("tail.12", 12);
    read("tail.again", 4);
    seek("tail.start", 0, 0);
    seek("tail.end", 0, 2);
    read("tail.none", 4);
    close("tail.close", 0);
}

static void seeking(void) {
    open("seek", ROOM, MMIO_READ);
    seek("seek.cur0", 0, 1);
    seek("seek.first", 40, 0);
    read("seek.read", 4);
    seek("seek.in", 40, 0);
    seek("seek.edge", 56, 0);
    read("seek.edge.read", 1);
    seek("seek.before", 55, 0);
    seek("seek.cur", 4, 1);
    seek("seek.minus", -1, 0);
    seek("seek.below", -100, 1);
    seek("seek.back", 10, 2);
    seek("seek.over", 201, 2);
    seek("seek.origin", 5, 3);
    fail_message = 2;
    fail_value = -1;
    seek("seek.fail.end", 0, 2);
    seek("seek.fail.set", 100, 0);
    read("seek.fail.read", 4);
    fail_message = -1;
    read("seek.after", 4);
    close("seek.close", 0);
    open("bare", 0, MMIO_READ);
    seek("bare.set", 30, 0);
    seek("bare.end", 0, 2);
    seek("bare.back", 30, 0);
    read("bare.read", 5);
    seek("bare.again", 35, 0);
    read("bare.read2", 5);
    advance("bare.advance", MMIO_READ, 0, 0);
    seek("bare.move", 20, 0);
    fail_message = 2;
    read("bare.fail", 5);
    fail_message = 0;
    read("bare.fail.read", 5);
    fail_message = -1;
    still = TRUE;
    seek("bare.still", 10, 0);
    read("bare.still.read", 5);
    read("bare.still.read2", 5);
    still = FALSE;
    close("bare.close", 0);
}

static void writing(void) {
    open("put", ROOM, MMIO_READWRITE);
    write("put.0", 0);
    write("put.4", 4);
    write("put.12", 12);
    write("put.1", 1);
    write("put.15", 15);
    write("put.16", 16);
    write("put.17", 17);
    write("put.3", 3);
    write("put.29", 29);
    write("put.40", 40);
    seek("put.back", 0, 0);
    read("put.read", 4);
    write("put.over", 4);
    seek("put.over.back", 2, 0);
    seek("put.over.far", 100, 0);
    write("put.far", 4);
    read("put.far.read", 4);
    read("put.far.read16", 16);
    write("put.dirty", 2);
    seek("put.dirty.end", 0, 2);
    write("put.tail", 2);
    flush("put.flush", 0);
    flush("put.flush.clean", 0);
    write("put.tail2", 2);
    flush("put.empty", MMIO_EMPTYBUF);
    flush("put.empty.again", MMIO_EMPTYBUF);
    write("put.tail3", 2);
    set_buffer("put.buffer", room, 8);
    write("put.tail4", 2);
    set_buffer("put.buffer.none", NULL, 0);
    write("put.bare", 2);
    flush("put.bare.flush", MMIO_EMPTYBUF);
    set_buffer("put.buffer.back", room, ROOM);
    write("put.tail5", 2);
    close("put.close", 0);
    line("put.length", (DWORD)length_now);
    open("bad", ROOM, MMIO_READWRITE);
    write("bad.fill", 4);
    fail_message = 1;
    fail_value = -1;
    flush("bad.flush", 0);
    write("bad.over", 20);
    seek("bad.seek", 100, 0);
    seek("bad.end", 0, 2);
    set_buffer("bad.buffer", room, 8);
    fail_value = 2;
    flush("bad.short", 0);
    fail_message = -1;
    write("bad.again", 4);
    fail_message = 2;
    fail_value = -1;
    seek("bad.away", 60, 0);
    write("bad.away.write", 4);
    flush("bad.away.flush", 0);
    fail_message = -1;
    write("bad.dirty", 2);
    fail_message = 1;
    close("bad.close", 0);
    fail_message = 4;
    fail_value = 0x33;
    close("bad.close2", 0);
    fail_message = -1;
    close("bad.close3", 0);
}

static void advancing(void) {
    open("step", ROOM, MMIO_READWRITE);
    advance("step.read", MMIO_READ, 0, 0);
    advance("step.partial", MMIO_READ, 4, 0);
    advance("step.end", MMIO_READ, 16, 0);
    advance("step.write", MMIO_WRITE, 5, DIRTY);
    advance("step.write2", MMIO_WRITE, 16, DIRTY);
    advance("step.both", MMIO_READWRITE, 3, 0);
    advance("step.both.dirty", MMIO_READWRITE, 3, DIRTY);
    advance("step.flag3", 3, 1, 0);
    seek("step.tail", 195, 0);
    advance("step.tail.read", MMIO_READ, 0, 0);
    advance("step.tail.end", MMIO_READ, 5, 0);
    advance("step.tail.more", MMIO_READ, 0, 0);
    title("step.null");
    done("step.null", mmioAdvance(mmio, NULL, MMIO_READ));
    seek("step.back", 0, 0);
    fail_message = 0;
    fail_value = -1;
    advance("step.fail.read", MMIO_READ, 0, 0);
    fail_message = 1;
    advance("step.fail.write", MMIO_WRITE, 5, DIRTY);
    fail_message = 2;
    advance("step.fail.seek", MMIO_WRITE, 5, DIRTY);
    fail_message = -1;
    close("step.close", 0);
}

static void chunks(void) {
    open("tree", 0, MMIO_READWRITE);
    put_at_place(0, FOURCC('R', 'I', 'F', 'F'));
    put_at_place(4, 100);
    put_at_place(8, FOURCC('W', 'A', 'V', 'E'));
    put_at_place(12, FOURCC('o', 'd', 'd', ' '));
    put_at_place(16, 3);
    put_at_place(24, FOURCC('d', 'a', 't', 'a'));
    put_at_place(28, 500);
    descend("tree.riff", 0);
    chunk.id = FOURCC('d', 'a', 't', 'a');
    descend("tree.data", MMIO_FINDCHUNK);
    ascend("tree.ascend");
    descend("tree.none", 0);
    seek("tree.back", 8, 0);
    create("tree.create", 4, 0);
    write("tree.write", 5);
    ascend("tree.up");
    create("tree.list", 3, MMIO_CREATELIST);
    write("tree.list.write", 2);
    ascend("tree.list.up");
    ascend("tree.list.twice");
    fail_message = 1;
    fail_value = -1;
    create("tree.fail", 3, MMIO_CREATERIFF);
    fail_value = 2;
    create("tree.short", 3, MMIO_CREATERIFF);
    fail_message = 0;
    fail_value = -1;
    descend("tree.fail.read", 0);
    fail_message = -1;
    chunk.flags = DIRTY;
    chunk.offset = 30;
    chunk.size = 1;
    seek("tree.before", 60, 0);
    fail_message = 1;
    ascend("tree.up.fail");
    fail_message = -1;
    close("tree.close", 0);
    quiet = TRUE;
    open("full", ROOM, MMIO_READWRITE);
    quiet = FALSE;
    create("full.riff", 0, MMIO_CREATERIFF);
    write("full.write", 3);
    ascend("full.up");
    write("full.after", 10);
    chunk.flags = DIRTY;
    chunk.offset = 8;
    chunk.size = 1;
    ascend("full.far");
    seek("full.back", 0, 0);
    descend("full.down", 0);
    close("full.close", 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmiostep: start\r\n");
    reading();
    seeking();
    writing();
    advancing();
    chunks();
    put("mmiostep: end\r\n");
    ExitProcess(42);
}
