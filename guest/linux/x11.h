// 試験の GUI アプリが X サーバーと話す所。libX11 と同じに、抽象名前空間の /tmp/.X11-unix/X0 につなぎ、無ければファイルの道筋につなぐ。
#ifndef SAKE_GUEST_X11_H
#define SAKE_GUEST_X11_H

#include "linux.h"

enum { SYS_socket = 359, SYS_connect = 362 };

void *memcpy(void *into, const void *from, word length) {
    for (word i = 0; i < length; i++) ((volatile u8 *)into)[i] = ((const u8 *)from)[i];
    return into;
}

void *memset(void *into, int value, word length) {
    for (word i = 0; i < length; i++) ((volatile u8 *)into)[i] = (u8)value;
    return into;
}

static int server;
static u32 base, root;

static void wants(int good) {
    if (!good) leave(1);
}

static void send(const void *bytes, word length) {
    wants(call3(SYS_write, (word)server, (word)bytes, length) == (sword)length);
}

static void receive(void *into, word length) {
    u8 *at = into;
    while (length > 0) {
        sword got = call3(SYS_read, (word)server, (word)at, length);
        wants(got > 0);
        at += got;
        length -= (word)got;
    }
}

static u32 word_at(const u8 *at) { return at[0] | (u32)at[1] << 8 | (u32)at[2] << 16 | (u32)at[3] << 24; }
static void put16(u8 *at, u32 value) { at[0] = (u8)value; at[1] = (u8)(value >> 8); }
static void put32(u8 *at, u32 value) { put16(at, value); put16(at + 2, value >> 16); }

static int dial(int abstract) {
    static const char path[] = "/tmp/.X11-unix/X0";
    u8 address[32];
    u32 length = sizeof(path) - 1;
    put16(address, 1);
    address[2] = 0;
    for (u32 i = 0; i < length; i++) address[2 + abstract + i] = (u8)path[i];
    address[2 + abstract + length] = 0;
    server = (int)call3(SYS_socket, 1, 1, 0);
    wants(server >= 0);
    if (call3(SYS_connect, (word)server, (word)address, 2 + 1 + length) == 0) return 1;
    call3(SYS_close, (word)server, 0, 0);
    return 0;
}

static void greet_server(void) {
    u8 hello[12] = {'l', 0, 11, 0};
    u8 answer[512];
    send(hello, sizeof(hello));
    receive(answer, 8);
    wants(answer[0] == 1);
    word length = (word)(answer[6] | answer[7] << 8) * 4;
    wants(8 + length <= sizeof(answer));
    receive(answer + 8, length);
    base = word_at(answer + 12);
    u32 vendor = answer[24] | (u32)answer[25] << 8;
    u32 formats = answer[29];
    root = word_at(answer + 40 + (vendor + 3) / 4 * 4 + formats * 8);
}

static u32 id(u32 number) { return base | number; }

static void create(u32 number, u32 parent, u32 x, u32 y, u32 width, u32 height, u32 border, u32 events) {
    u8 request[36] = {1};
    put16(request + 2, 9);
    put32(request + 4, id(number));
    put32(request + 8, parent);
    put16(request + 12, x);
    put16(request + 14, y);
    put16(request + 16, width);
    put16(request + 18, height);
    put16(request + 20, border);
    put32(request + 28, 0x800);
    put32(request + 32, events);
    send(request, sizeof(request));
}

static void title(u32 number, const char *text) {
    u8 request[64] = {18};
    u32 length_of = (u32)length(text);
    u32 units = 6 + (length_of + 3) / 4;
    put16(request + 2, units);
    put32(request + 4, id(number));
    put32(request + 8, 39);
    put32(request + 12, 31);
    request[16] = 8;
    put32(request + 20, length_of);
    for (u32 i = 0; i < length_of; i++) request[24 + i] = (u8)text[i];
    send(request, units * 4);
}

static void show(u32 number) {
    u8 request[8] = {8};
    put16(request + 2, 2);
    put32(request + 4, id(number));
    send(request, sizeof(request));
}

#endif
