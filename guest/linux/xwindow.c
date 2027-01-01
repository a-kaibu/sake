// X11 のプロトコルを直に話す小さな GUI アプリ。名前の欄に打って (Backspace で一文字、Ctrl+U で全部消える) Greet を押すか Enter を打つと挨拶を書き、Quit で終了コード 42 で終わる。
#include "x11.h"

enum { KEY_PRESS = 1, BUTTON_PRESS = 4, BUTTON_RELEASE = 8, EXPOSURE = 0x8000 };
enum { WINDOW = 1, FIELD, GREET, QUIT, PEN, LETTERS };
enum { PER_MOST = 8, KEYS = 248, NAME_MOST = 16 };
enum { CONTROL_HELD = 4, XK_BACKSPACE = 0xff08, XK_RETURN = 0xff0d };

static u8 symbols[KEYS * PER_MOST * 4];
static int per;
static u8 name[NAME_MOST];
static u32 typed, greeted;

static void clear(u32 number) {
    u8 request[16] = {61};
    put16(request + 2, 4);
    put32(request + 4, id(number));
    send(request, sizeof(request));
}

static void draw(u32 number, u32 x, u32 y, const u8 *letters, u32 count) {
    u8 request[80] = {76, (u8)count};
    u32 units = 4 + (count + 3) / 4;
    put16(request + 2, units);
    put32(request + 4, id(number));
    put32(request + 8, id(PEN));
    put16(request + 12, x);
    put16(request + 14, y);
    for (u32 i = 0; i < count; i++) request[16 + i] = letters[i];
    send(request, units * 4);
}

static void literal(u32 number, u32 x, u32 y, const char *words) {
    draw(number, x, y, (const u8 *)words, (u32)length(words));
}

static void draw_field(void) {
    clear(FIELD);
    if (typed > 0) draw(FIELD, 2, 13, name, typed);
}

// 挨拶の行を `line` に作る。長さを返す。
static u32 greeting_line(u8 *line) {
    static const char hello[] = "hello ";
    u32 at = 0;
    for (; hello[at] != 0; at++) line[at] = (u8)hello[at];
    for (u32 i = 0; i < greeted; i++) line[at++] = name[i];
    return at;
}

static void draw_window(void) {
    literal(WINDOW, 10, 20, "Name:");
    if (greeted > 0) {
        u8 line[64];
        u32 count = greeting_line(line);
        draw(WINDOW, 10, 85, line, count);
    }
}

static void read_keyboard(void) {
    u8 request[8] = {101};
    u8 answer[32];
    put16(request + 2, 2);
    request[4] = 8;
    request[5] = KEYS;
    send(request, sizeof(request));
    receive(answer, sizeof(answer));
    wants(answer[0] == 1);
    per = answer[1];
    wants(per >= 2 && per <= PER_MOST);
    receive(symbols, word_at(answer + 4) * 4);
}

static void greet(void) {
    u8 line[64];
    greeted = typed;
    u32 count = greeting_line(line);
    line[count] = '\n';
    call3(SYS_write, 1, (word)line, count + 1);
    clear(WINDOW);
    draw_window();
}

static void press_key(u8 code, u32 state) {
    u32 symbol = word_at(symbols + ((u32)(code - 8) * (u32)per + (state & 1)) * 4);
    if (symbol == XK_RETURN) {
        greet();
    } else if (symbol == XK_BACKSPACE && typed > 0) {
        typed--;
        draw_field();
    } else if ((state & CONTROL_HELD) != 0 && symbol == 'u') {
        typed = 0;
        draw_field();
    } else if ((state & CONTROL_HELD) == 0 && symbol >= 0x20 && symbol <= 0x7e && typed < NAME_MOST) {
        name[typed++] = (u8)symbol;
        draw_field();
    }
}

static void release_button(u32 window) {
    if (window == id(GREET)) greet();
    if (window == id(QUIT)) leave(42);
}

static void expose(u32 window) {
    if (window == id(WINDOW)) draw_window();
    if (window == id(FIELD)) draw_field();
    if (window == id(GREET)) literal(GREET, 12, 14, "Greet");
    if (window == id(QUIT)) literal(QUIT, 18, 14, "Quit");
}

int start(word *stack) {
    (void)stack;
    if (!dial(1)) wants(dial(0));
    greet_server();
    read_keyboard();

    u8 open_font[20] = {45};
    put16(open_font + 2, 5);
    put32(open_font + 4, id(LETTERS));
    put16(open_font + 8, 5);
    for (u32 i = 0; i < 5; i++) open_font[12 + i] = (u8)"fixed"[i];
    send(open_font, sizeof(open_font));

    create(WINDOW, root, 20, 20, 220, 100, 0, EXPOSURE);
    create(FIELD, id(WINDOW), 60, 8, 120, 18, 1, KEY_PRESS | BUTTON_PRESS | EXPOSURE);
    create(GREET, id(WINDOW), 60, 40, 60, 20, 1, BUTTON_PRESS | BUTTON_RELEASE | EXPOSURE);
    create(QUIT, id(WINDOW), 130, 40, 60, 20, 1, BUTTON_PRESS | BUTTON_RELEASE | EXPOSURE);
    title(WINDOW, "X greeting");
    title(FIELD, "Name");

    u8 pen[20] = {55};
    put16(pen + 2, 5);
    put32(pen + 4, id(PEN));
    put32(pen + 8, id(WINDOW));
    put32(pen + 12, 0x4000);
    put32(pen + 16, id(LETTERS));
    send(pen, sizeof(pen));

    show(FIELD);
    show(GREET);
    show(QUIT);
    show(WINDOW);

    for (;;) {
        u8 event[32];
        receive(event, sizeof(event));
        wants(event[0] != 0);
        switch (event[0] & 0x7f) {
        case 2: press_key(event[1], event[28]); break;
        case 5: release_button(word_at(event + 12)); break;
        case 12: expose(word_at(event + 4)); break;
        default: break;
        }
    }
}
