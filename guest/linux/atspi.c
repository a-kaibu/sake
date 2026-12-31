// アクセシビリティ (AT-SPI) のバスに部品を知らせる小さな GUI アプリ。窓は X サーバーに作り、部品の役割と名前は D-Bus で答える。
// 欄を本物のポインタで押すとキー入力を受け、Greet の動作で挨拶を書き、Quit の動作で終了コード 42 で終わる。
// Open のメニューの項目は、本物の GTK の小窓を開く項目と同じに、動作 (`DoAction`) には返事をせず、ポインタで押すと chosen と書く。
// Freeze の動作の後は、バスを読まずに、長い時限で待ち続ける。
#include "x11.h"
#include "dbus.h"

enum { WINDOW = 1 };
enum { KEY_PRESS = 1, BUTTON_PRESS = 4 };
enum { APPLICATION, FRAME, LABEL, ENTRY, GREET, QUIT, OPEN, FREEZE, PARTS };
enum { PER_MOST = 8, KEYS = 248, NAME_MOST = 16 };

// AT-SPI の役割の番号と、状態のビット (editable・sensitive・showing)。
static const u32 roles[PARTS] = {75, 23, 29, 61, 43, 43, 35, 43};
static const u32 shown = 1u << 24 | 1u << 25, editable = 1u << 7;

static u8 symbols[KEYS * PER_MOST * 4];
static int per;
static char typed[NAME_MOST + 1], greeting[NAME_MOST + 8] = "Name:";
static u32 count;
static int pressed, frozen;

static const char *named(u32 part) {
    static const char *names[PARTS] = {"atspi", "AT greeting", 0, "", "Greet", "Quit", "Open", "Freeze"};
    return part == LABEL ? greeting : names[part];
}

static void path_of(u32 part, char *into) {
    static const char root[] = "/org/a11y/atspi/accessible/";
    word at = 0;
    for (; root[at]; at++) into[at] = root[at];
    if (part == APPLICATION) {
        for (const char *tail = "root"; *tail; tail++) into[at++] = *tail;
    } else {
        into[at++] = (char)('0' + part);
    }
    into[at] = 0;
}

static u32 part_of(const char *path) {
    for (u32 part = 0; part < PARTS; part++) {
        char own[64];
        path_of(part, own);
        if (same(own, path)) return part;
    }
    leave(2);
}

static void interfaces(u32 part) {
    const char *names[4] = {"org.a11y.atspi.Accessible", 0, 0, 0};
    u32 many = 1;
    if (part == ENTRY) names[many++] = "org.a11y.atspi.Component", names[many++] = "org.a11y.atspi.EditableText", names[many++] = "org.a11y.atspi.Text";
    if (part == OPEN) names[many++] = "org.a11y.atspi.Component";
    if (part >= GREET) names[many++] = "org.a11y.atspi.Action";
    u32 array = open_array(4);
    for (u32 i = 0; i < many; i++) add_string(names[i]);
    close_array(array, 4);
}

static void children(u32 part, const char *self) {
    u32 first = part == APPLICATION ? FRAME : LABEL, last = part == APPLICATION ? FRAME : part == FRAME ? FREEZE : 0;
    u32 array = open_array(8);
    for (u32 child = first; child <= last; child++) {
        char path[64];
        path_of(child, path);
        align(8);
        add_string(self);
        add_string(path);
    }
    close_array(array, 8);
}

// 呼び出し一つに答える。Quit の動作なら、答えた後で終わる。
static void answer(const struct incoming *call, const char *self) {
    int ends = 0;
    if (same(call->member, "Set")) {
        reply(call, "");
    } else {
        u32 part = part_of(call->path);
        if (same(call->member, "GetRole")) {
            reply(call, "u");
            add_u32(roles[part]);
        } else if (same(call->member, "Get")) {
            reply(call, "v");
            add_signature("s");
            add_string(named(part));
        } else if (same(call->member, "GetState")) {
            reply(call, "au");
            add_u32(8);
            add_u32(shown | (part == ENTRY ? editable : 0));
            add_u32(0);
        } else if (same(call->member, "GetInterfaces")) {
            reply(call, "as");
            interfaces(part);
        } else if (same(call->member, "GetChildren")) {
            reply(call, "a(so)");
            children(part, self);
        } else if (same(call->member, "GetText")) {
            reply(call, "s");
            add_string(typed);
        } else if (same(call->member, "GetExtents")) {
            reply(call, "(iiii)");
            align(8);
            add_u32(10), add_u32(part == OPEN ? 60 : 30), add_u32(100), add_u32(20);
        } else if (same(call->member, "SetTextContents")) {
            const char *text_of = (const char *)call->body + 4;
            for (count = 0; count < NAME_MOST && text_of[count]; count++) typed[count] = text_of[count];
            typed[count] = 0;
            reply(call, "b");
            add_u32(1);
        } else if (same(call->member, "DoAction")) {
            if (part == OPEN) return;
            frozen = part == FREEZE;
            if (part == GREET) {
                u32 at = 0;
                for (const char *hello = "hello "; *hello; hello++) greeting[at++] = *hello;
                for (u32 i = 0; i <= count; i++) greeting[at++] = typed[i];
                text(greeting);
                text("\n");
            }
            ends = part == QUIT;
            reply(call, "b");
            add_u32(1);
        } else {
            leave(3);
        }
    }
    deliver();
    if (ends) leave(42);
}

static void read_keyboard(void) {
    u8 request[8] = {101};
    u8 got[32];
    put16(request + 2, 2);
    request[4] = 8;
    request[5] = KEYS;
    send(request, sizeof(request));
    receive(got, sizeof(got));
    wants(got[0] == 1);
    per = got[1];
    wants(per >= 2 && per <= PER_MOST);
    receive(symbols, word_at(got + 4) * 4);
}

static void event(void) {
    u8 got[32];
    receive(got, sizeof(got));
    wants(got[0] != 0);
    if ((got[0] & 0x7f) == BUTTON_PRESS) {
        // event-y は 26 バイト目から。Open の項目は欄より下にある。
        if ((got[26] | got[27] << 8) >= 60) {
            text("chosen\n");
        } else {
            pressed = 1;
        }
    }
    if ((got[0] & 0x7f) == 2 && pressed) {
        u32 symbol = word_at(symbols + ((u32)(got[1] - 8) * (u32)per + (got[28] & 1)) * 4);
        if (symbol >= 0x20 && symbol <= 0x7e && count < NAME_MOST) typed[count++] = (char)symbol, typed[count] = 0;
    }
}

int start(word *stack) {
    if (!dial(1)) wants(dial(0));
    greet_server();
    read_keyboard();
    create(WINDOW, root, 0, 0, 200, 100, 0, KEY_PRESS | BUTTON_PRESS);
    title(WINDOW, "AT greeting");
    show(WINDOW);

    char self[32];
    join(stack, self);
    char path[64];
    path_of(APPLICATION, path);
    call_method("org.a11y.atspi.Registry", path, "org.a11y.atspi.Socket", "Embed", "(so)");
    align(8);
    add_string(self);
    add_string(path);
    deliver();

    // (引数があれば、点滅するキャレットと同じ時限で起き続ける: 出て 800 ミリ秒、消えて 400 ミリ秒)
    int blinking = stack[0] > 1, shown_caret = 1;
    for (;;) {
        struct { int fd; short events, revents; } watched[2] = {{server, 1, 0}, {bus, 1, 0}};
        int ready = (int)call3(SYS_poll, (word)watched, frozen ? 1 : 2, (word)(frozen ? 60000 : blinking ? (shown_caret ? 800 : 400) : -1));
        wants(ready > 0 || ((blinking || frozen) && ready == 0));
        if (ready == 0) {
            shown_caret = !shown_caret;
            continue;
        }
        if (watched[0].revents) event();
        if (watched[1].revents) {
            struct incoming incoming;
            take_message(&incoming);
            if (incoming.type == 1) answer(&incoming, self);
        }
    }
}
