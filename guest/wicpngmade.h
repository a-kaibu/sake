/* PNG をゲストの中で組む手順: 塊と見出し。 */
#ifndef SAKE_GUEST_WICPNGMADE_H
#define SAKE_GUEST_WICPNGMADE_H

static unsigned char work[400000];
static DWORD used, at_length;

static void one(DWORD value) {
    work[used++] = (unsigned char)value;
}

static void four(DWORD value) {
    one(value >> 24);
    one(value >> 16);
    one(value >> 8);
    one(value);
}

static void begin(const char *name) {
    at_length = used;
    four(0);
    while (*name != 0) {
        one((unsigned char)*name++);
    }
}

static void end(void) {
    DWORD now = used;
    used = at_length;
    four(now - at_length - 8);
    used = now;
    four(0);
}

static void header(DWORD w, DWORD h, DWORD depth, DWORD laced) {
    static const unsigned char signature[8] = {0x89, 'P', 'N', 'G', 13, 10, 26, 10};
    DWORD i;
    used = 0;
    for (i = 0; i < 8; i++) {
        one(signature[i]);
    }
    begin("IHDR");
    four(w);
    four(h);
    one(depth);
    one(0);
    one(0);
    one(0);
    one(laced);
    end();
}

#endif
