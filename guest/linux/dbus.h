// 試験の GUI アプリが D-Bus で話す所: 認証、伝文の組み立てと読み取り (リトルエンディアンだけ)。
#ifndef SAKE_GUEST_DBUS_H
#define SAKE_GUEST_DBUS_H

#include "x11.h"

enum { MESSAGE_MOST = 4096 };

static int bus;
static u8 out[MESSAGE_MOST], in[MESSAGE_MOST];
static u32 used, body_from, serial;

static void align(u32 to) {
    while (used % to) out[used++] = 0;
}

static void add_byte(u8 value) {
    wants(used < MESSAGE_MOST);
    out[used++] = value;
}

static void add_u32(u32 value) {
    align(4);
    wants(used + 4 <= MESSAGE_MOST);
    put32(out + used, value);
    used += 4;
}

static void add_string(const char *value) {
    u32 size = (u32)length(value);
    add_u32(size);
    for (u32 i = 0; i <= size; i++) add_byte((u8)value[i]);
}

static void add_signature(const char *value) {
    u32 size = (u32)length(value);
    add_byte((u8)size);
    for (u32 i = 0; i <= size; i++) add_byte((u8)value[i]);
}

// 要素の揃えが `of` の配列を始める。長さを書く位置を返す。
static u32 open_array(u32 of) {
    align(4);
    u32 at = used;
    add_u32(0);
    align(of);
    return at;
}

static void close_array(u32 at, u32 of) {
    u32 from = (at + 4 + of - 1) / of * of;
    put32(out + at, used - from);
}

static void field(u8 code, const char *type, const char *value) {
    align(8);
    add_byte(code);
    add_signature(type);
    if (type[0] == 'g') add_signature(value);
    else add_string(value);
}

static void header(u8 type, u32 *fields) {
    used = 0;
    add_byte('l');
    add_byte(type);
    add_byte(0);
    add_byte(1);
    add_u32(0);
    add_u32(++serial);
    *fields = open_array(8);
}

static void body(u32 fields) {
    close_array(fields, 8);
    align(8);
    body_from = used;
}

static void call_method(const char *to, const char *path, const char *interface, const char *member, const char *signature) {
    u32 fields;
    header(1, &fields);
    field(1, "o", path);
    field(6, "s", to);
    field(2, "s", interface);
    field(3, "s", member);
    if (signature[0]) field(8, "g", signature);
    body(fields);
}

// 読んだ伝文。文字の欄は受信の置き場を指す。
struct incoming {
    u8 type;
    u32 serial;
    const char *path, *member, *sender;
    const u8 *body;
};

static void reply(const struct incoming *call, const char *signature) {
    u32 fields;
    header(2, &fields);
    align(8);
    add_byte(5);
    add_signature("u");
    add_u32(call->serial);
    field(6, "s", call->sender);
    if (signature[0]) field(8, "g", signature);
    body(fields);
}

// 組み立てた伝文を送る。
static void deliver(void) {
    put32(out + 4, used - body_from);
    wants(call3(SYS_write, (word)bus, (word)out, used) == (sword)used);
}

static void fill(u8 *into, word size) {
    while (size > 0) {
        sword got = call3(SYS_read, (word)bus, (word)into, size);
        wants(got > 0);
        into += got;
        size -= (word)got;
    }
}

static void take_message(struct incoming *found) {
    fill(in, 16);
    wants(in[0] == 'l');
    u32 size = word_at(in + 4), fields = word_at(in + 12);
    u32 head = (16 + fields + 7) / 8 * 8;
    wants(head + size <= MESSAGE_MOST);
    fill(in + 16, head + size - 16);
    *found = (struct incoming){in[1], word_at(in + 8), "", "", "", in + head};
    for (u32 at = 16; at < 16 + fields; at = (at + 7) / 8 * 8) {
        u8 code = in[at], type = in[at + 2];
        at += 4;
        if (type == 'g') {
            at += in[at] + 2u;
            continue;
        }
        at = (at + 3) / 4 * 4;
        if (type == 'u') {
            at += 4;
            continue;
        }
        const char *value = (const char *)in + at + 4;
        at += 4 + word_at(in + at) + 1;
        if (code == 1) found->path = value;
        if (code == 3) found->member = value;
        if (code == 7) found->sender = value;
    }
}

// 環境変数の番地につないで認証し、`Hello` でもらった名前を `name` に置く。
static void join(const word *stack, char *name) {
    static const char wanted[] = "AT_SPI_BUS_ADDRESS=unix:path=";
    char **variables = (char **)(stack + 1) + stack[0] + 1;
    const char *path = 0;
    for (; *variables && !path; variables++) {
        u32 at = 0;
        while (wanted[at] && (*variables)[at] == wanted[at]) at++;
        if (!wanted[at]) path = *variables + at;
    }
    wants(path != 0);
    u8 address[110] = {1};
    u32 size = (u32)length(path);
    wants(size < sizeof(address) - 3);
    for (u32 i = 0; i <= size; i++) address[2 + i] = (u8)path[i];
    bus = (int)call3(SYS_socket, 1, 1, 0);
    wants(bus >= 0 && call3(SYS_connect, (word)bus, (word)address, 3 + size) == 0);
    static const char auth[] = "\0AUTH EXTERNAL 31303030\r\n";
    wants(call3(SYS_write, (word)bus, (word)auth, sizeof(auth) - 1) == (sword)sizeof(auth) - 1);
    u8 last = 0;
    while (last != '\n') fill(&last, 1);
    wants(call3(SYS_write, (word)bus, (word) "BEGIN\r\n", 7) == 7);
    call_method("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", "");
    deliver();
    struct incoming got;
    do take_message(&got);
    while (got.type != 2);
    u32 units = word_at(got.body);
    wants(units < 32);
    for (u32 i = 0; i <= units; i++) name[i] = (char)got.body[4 + i];
}

#endif
