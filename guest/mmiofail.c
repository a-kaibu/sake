/*
 * mmio の手続きが失敗したときと、塊・入れ物・閉じることの境の縦断シナリオ (winmm の mmioRead・mmioWrite・mmioSeek・mmioFlush・mmioSetBuffer・
 * mmioAdvance・mmioAscend・mmioClose と、呼び手の手続き)。
 *
 * 書くもの: 途中まで写した後で手続きが失敗するか足りない数を返すときの答えと欄、書いていない入れ物を空にする mmioFlush、奇数の正しい大きさの塊と
 * 塊の始まりより前からの mmioAscend、手続きが断る mmioClose、入れ物と MMIO_ALLOCBUF を共に渡す開き方、確保した入れ物のメモリのファイル。
 */
#include "mmiostep.h"

#define MMIO_ALLOCBUF 0x10000u
#define MMIO_EXIST 0x4000u

static void fail(LONG message, LONG value) {
    fail_message = message;
    fail_value = value;
}

static void reading(void) {
    open("half", ROOM, MMIO_READWRITE);
    read("half.4", 4);
    fail(0, -1);
    read("half.fill", 14);
    fail(-1, 0);
    seek("half.back", 0, 0);
    read("half.4b", 4);
    fail(0, -1);
    read("half.direct", 30);
    fail(-1, 0);
    seek("half.back2", 0, 0);
    read("half.4c", 4);
    fail(0, 0);
    read("half.none", 30);
    fail(-1, 0);
    seek("half.back3", 0, 0);
    read("half.4d", 4);
    flush("half.empty", MMIO_EMPTYBUF);
    read("half.after", 4);
    seek("half.away", 100, 0);
    fail(2, -1);
    advance("half.advance", MMIO_READ, 0, 0);
    read("half.long", 20);
    fail(-1, 0);
    close("half.close", 0);
}

static void writing(const char *name, LONG value) {
    put(name);
    put("\r\n");
    open("w", ROOM, MMIO_READWRITE);
    write("w.4", 4);
    fail(5, value);
    flush("w.flush", 0);
    fail(-1, 0);
    write("w.4b", 4);
    fail(5, value);
    flush("w.flush.empty", MMIO_EMPTYBUF);
    fail(-1, 0);
    write("w.4c", 4);
    fail(5, value);
    write("w.fits", 14);
    fail(-1, 0);
    write("w.4d", 4);
    fail(5, value);
    write("w.long", 40);
    fail(-1, 0);
    write("w.4e", 4);
    fail(5, value);
    seek("w.seek", 100, 0);
    fail(-1, 0);
    write("w.4f", 4);
    fail(5, value);
    seek("w.seek.end", 0, 2);
    fail(-1, 0);
    write("w.4g", 4);
    fail(5, value);
    read("w.read", 4);
    fail(-1, 0);
    write("w.4h", 4);
    fail(5, value);
    advance("w.advance", MMIO_WRITE, 3, DIRTY);
    fail(-1, 0);
    write("w.4i", 4);
    fail(5, value);
    advance("w.advance.read", MMIO_READ, 3, DIRTY);
    fail(-1, 0);
    write("w.4j", 4);
    fail(5, value);
    set_buffer("w.buffer", room, 8);
    fail(-1, 0);
    set_buffer("w.buffer.back", room, ROOM);
    write("w.4k", 4);
    fail(1, value);
    write("w.direct", 40);
    fail(-1, 0);
    set_buffer("w.bare", NULL, 0);
    fail(1, value);
    write("w.bare.write", 6);
    fail(-1, 0);
    set_buffer("w.back", room, ROOM);
    write("w.4l", 4);
    fail(5, value);
    close("w.close", 0);
    fail(-1, 0);
    close("w.close2", 0);
}

static void closing(void) {
    open("shut", ROOM, MMIO_READWRITE);
    write("shut.4", 4);
    fail(4, 0x33);
    close("shut.close", 0);
    fail(-1, 0);
    close("shut.close2", 0);
    title("shut.read");
    answer("shut.read", (DWORD)mmioRead(mmio, user, 4));
    end();
    title("shut.write");
    answer("shut.write", (DWORD)mmioWrite(mmio, user, 4));
    end();
    title("shut.seek");
    answer("shut.seek", (DWORD)mmioSeek(mmio, 0, 0));
    end();
}

static void chunks(void) {
    open("odd", 0, MMIO_READWRITE);
    create("odd.create", 3, 0);
    write("odd.write", 3);
    ascend("odd.up");
    create("odd.create2", 3, 0);
    write("odd.write2", 4);
    seek("odd.back", -8, 1);
    ascend("odd.before");
    seek("odd.start", 0, 0);
    ascend("odd.first");
    create("odd.create3", 3, 0);
    write("odd.write3", 3);
    fail(1, -1);
    ascend("odd.pad");
    fail(-1, 0);
    close("odd.close", 0);
}

static HMMIO plain(const char *name, DWORD code, void *buffer, LONG size, DWORD grow, DWORD flags) {
    MMIOINFO info;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        ((BYTE *)&info)[i] = 0;
    }
    info.io_proc_code = code;
    if (code == 0) {
        info.io_proc = (void *)procedure;
    }
    info.buffer = buffer;
    info.buffer_size = size;
    info.info[0] = grow;
    title(name);
    mmio = mmioOpenA(NULL, &info, flags);
    answer(name, mmio != NULL);
    end();
    return mmio;
}

static void buffers(void) {
    DWORD memory = FOURCC('M', 'E', 'M', ' ');
    plain("both.open", 0, room, ROOM, 0, MMIO_READ | MMIO_ALLOCBUF);
    state();
    set_buffer("both.none", NULL, 0);
    close("both.close", 0);
    plain("empty.open", 0, room, 0, 0, MMIO_READ | MMIO_ALLOCBUF);
    state();
    close("empty.close", 0);
    plain("bare.open", 0, room, 0, 0, MMIO_READ);
    state();
    set_buffer("bare.alloc", NULL, 8);
    set_buffer("bare.alloc.none", NULL, 0);
    close("bare.close", 0);
    plain("memory.open", memory, NULL, 0, 0, MMIO_READWRITE | MMIO_ALLOCBUF);
    state();
    write("memory.write", 4);
    close("memory.close", 0);
    plain("memory.grow", memory, NULL, 8, 16, MMIO_READWRITE);
    write("memory.grow.8", 8);
    advance("memory.grow.advance", MMIO_WRITE, 8, DIRTY);
    write("memory.grow.1", 1);
    write("memory.grow.40", 40);
    seek("memory.grow.seek", 60, 0);
    set_buffer("memory.grow.buffer", room, ROOM);
    write("memory.grow.own", 4);
    close("memory.grow.close", 0);
    title("exist");
    line("exist", (DWORD)(__SIZE_TYPE__)plain("exist.open", 0, NULL, 0, 0, MMIO_EXIST));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mmiofail: start\r\n");
    reading();
    writing("minus:", -1);
    writing("short:", 2);
    closing();
    chunks();
    buffers();
    put("mmiofail: end\r\n");
    ExitProcess(42);
}
