/*
 * 道を分ける関数と組み立てる関数 (`_splitpath`・`_makepath` の仲間) のゲストの型紙。UNIT と関数の名前を決めた crtpath.c・wcspath.c
 * (分ける側) と crtmake.c・wcsmake.c (組み立てる側、MAKES を決める) が取り込む。
 *
 * 入れ物は呼ぶ前に `~` で埋め、書かれた所の後ろまで (終わりの 0 は `.`、続きの `~` は除く) を書く。印は safecall.h。
 * - split.道: 四つの部分。sized.道.大きさ: 四つの入れ物が全てその大きさの `_s`。one.番号.大きさ: 一つの入れ物だけがその大きさ。
 * - long.部分.長さ: 長い部分の、書かれた長さ。
 * - make.D.R.N: 番号 D の装置、R の場所、N の名前に、拡張子ごとの答えを並べる。room.番号: 大きさごとの `_s`。
 * - pages.*: 932 の多バイトのコードページにした時 (0x5C と 0x2E を後ろに持つ二バイトの文字)。
 */
#include "row.h"
#include "crt.h"
#include "crtcase.h"

#define ROOM 24
#include "safecall.h"

IMPORT void SPLIT(const UNIT *path, UNIT *drive, UNIT *place, UNIT *name, UNIT *kind);
IMPORT int SPLIT_S(const UNIT *path, UNIT *drive, size_t drives, UNIT *place, size_t places, UNIT *name, size_t names, UNIT *kind, size_t kinds);
IMPORT void MAKE(UNIT *path, const UNIT *drive, const UNIT *place, const UNIT *name, const UNIT *kind);
IMPORT int MAKE_S(UNIT *path, size_t size, const UNIT *drive, const UNIT *place, const UNIT *name, const UNIT *kind);

/* 組み立てる側の文字列は短いので、入れ物を小さくして命令の数を抑える。 */
#ifdef MAKES
#define WIDE_ROOM 64
#else
#define WIDE_ROOM 700
#endif
static UNIT parts[4][WIDE_ROOM];
static UNIT given_path[WIDE_ROOM];
static UNIT pieces[4][WIDE_ROOM];

static void fill(UNIT *text) {
    DWORD at;
    for (at = 0; at < WIDE_ROOM; at++) {
        text[at] = '~';
    }
}

static void clear_parts(void) {
    DWORD at;
    for (at = 0; at < 4; at++) {
        fill(parts[at]);
    }
}

static UNIT *spell(UNIT *to, const char *from) {
    DWORD at = 0;
    if (from == NULL) {
        return NULL;
    }
    do {
        to[at] = (UNIT)(unsigned char)from[at];
    } while (from[at++] != 0);
    return to;
}

/* 書かれた所。 */
static void add_written(const UNIT *text) {
    DWORD count = WIDE_ROOM;
    DWORD at;
    while (count != 0 && text[count - 1] == '~') {
        count--;
    }
    add('[');
    for (at = 0; at < count; at++) {
        DWORD unit = sizeof(UNIT) == 1 ? (unsigned char)text[at] : (unsigned short)text[at];
        if (unit == 0) {
            add('.');
        } else if (unit < 0x7F) {
            add((char)unit);
        } else {
            add('{');
            add_number(unit);
            add('}');
        }
    }
    add(']');
}

static void add_parts(void) {
    DWORD at;
    for (at = 0; at < 4; at++) {
        add_written(parts[at]);
    }
}

#ifndef MAKES
static const char *const PATHS[] = {
    "", "a", "a.b", "a.b.c", ".b", ".", "..", "a.", "c:", "c:a", "c:a.b", "c:\\", "c:\\a", "c:\\a\\", "c:\\a\\b.c", "c:/a/b.c", "\\a", "\\\\s\\t\\u.v", "a\\b.c\\d", "a.b\\c", "a/b\\c.d", "cc:a", ":a", "a:b:c", "a\\b:c", "::", "c:.", "c:..\\x", "a b.c d", "\\", "/", "a\\.b", "x:\\y.z\\", "\\\\?\\c:\\a.b",
};

static void splits(void) {
    DWORD at, size;
    for (at = 0; at < sizeof PATHS / sizeof PATHS[0]; at++) {
        clear_parts();
        spell(given_path, PATHS[at]);
        begin();
        SPLIT(given_path, parts[0], parts[1], parts[2], parts[3]);
        add_text("split.");
        add_text(PATHS[at]);
        add('=');
        add_marks();
        add_parts();
        finish();
    }
    for (at = 0; at < sizeof PATHS / sizeof PATHS[0]; at++) {
        for (size = 1; size < 6; size++) {
            int got;
            clear_parts();
            spell(given_path, PATHS[at]);
            begin();
            got = SPLIT_S(given_path, parts[0], size, parts[1], size, parts[2], size, parts[3], size);
            add_text("sized.");
            add_text(PATHS[at]);
            add('.');
            add_number(size);
            add('=');
            add_number((DWORD)got);
            add_marks();
            add_parts();
            finish();
        }
    }
    /* 五番目は一つも足りなくない大きさ。 */
    for (at = 0; at < 4; at++) {
        for (size = 0; size < 7; size++) {
            size_t sizes[4] = {8, 8, 8, 8};
            int got;
            sizes[at] = size;
            clear_parts();
            spell(given_path, "c:\\ab\\cd.ef");
            begin();
            got = SPLIT_S(given_path, parts[0], sizes[0], parts[1], sizes[1], parts[2], sizes[2], parts[3], sizes[3]);
            add_label("one", at, size);
            add_number((DWORD)got);
            add_marks();
            add_parts();
            finish();
        }
    }
    /* 受け取らない部分。 */
    for (at = 0; at < 16; at++) {
        int got;
        clear_parts();
        spell(given_path, "c:\\ab\\cd.ef");
        begin();
        SPLIT(given_path, at & 1 ? NULL : parts[0], at & 2 ? NULL : parts[1], at & 4 ? NULL : parts[2], at & 8 ? NULL : parts[3]);
        add_text("some.");
        add_number(at);
        add('=');
        add_marks();
        add_parts();
        clear_parts();
        begin();
        got = SPLIT_S(given_path, at & 1 ? NULL : parts[0], at & 1 ? 0 : 8, at & 2 ? NULL : parts[1], at & 2 ? 0 : 8, at & 4 ? NULL : parts[2], at & 4 ? 0 : 8, at & 8 ? NULL : parts[3], at & 8 ? 0 : 8);
        add(' ');
        add_number((DWORD)got);
        add_marks();
        add_parts();
        finish();
    }
}

static DWORD written(const UNIT *text) {
    DWORD count = 0;
    while (count < WIDE_ROOM && text[count] != 0) {
        count++;
    }
    return count;
}

/* 一つの部分が長い道。 */
static void longs(void) {
    static const DWORD LENGTHS[] = {253, 254, 255, 256, 257, 300, 512};
    DWORD part, at, i;
    for (part = 1; part < 4; part++) {
        for (at = 0; at < sizeof LENGTHS / sizeof LENGTHS[0]; at++) {
            DWORD count = LENGTHS[at];
            int got;
            for (i = 0; i < count; i++) {
                given_path[i] = 'a';
            }
            if (part == 1) {
                given_path[count - 1] = '\\';
            } else if (part == 3) {
                given_path[0] = '.';
            }
            given_path[count] = 0;
            clear_parts();
            begin();
            SPLIT(given_path, parts[0], parts[1], parts[2], parts[3]);
            add_label("long", part, count);
            add_marks();
            for (i = 0; i < 4; i++) {
                add(' ');
                add_number(written(parts[i]));
            }
            clear_parts();
            begin();
            got = SPLIT_S(given_path, parts[0], 3, parts[1], 256, parts[2], 256, parts[3], 256);
            add(' ');
            add_number((DWORD)got);
            add_marks();
            for (i = 0; i < 4; i++) {
                add(' ');
                add_number(written(parts[i]));
            }
            clear_parts();
            begin();
            got = SPLIT_S(given_path, parts[0], 3, parts[1], 600, parts[2], 600, parts[3], 600);
            add(' ');
            add_number((DWORD)got);
            add_marks();
            for (i = 0; i < 4; i++) {
                add(' ');
                add_number(written(parts[i]));
            }
            /* 組み立ても同じ長さで。 */
            fill(parts[0]);
            begin();
            MAKE(parts[0], NULL, part == 1 ? given_path : NULL, part == 2 ? given_path : NULL, part == 3 ? given_path : NULL);
            add(' ');
            add_marks();
            add_number(written(parts[0]));
            finish();
        }
    }
}

#else
static const char *const DRIVES[] = {NULL, "", "c", "c:", "cd", ":"};
static const char *const PLACES[] = {NULL, "", "a", "a\\", "a/", "\\", "\\a", "a\\\\"};
static const char *const NAMES[] = {NULL, "", "f", "f."};
static const char *const KINDS[] = {NULL, "", "e", ".e", ".", "..e"};

static void makes(void) {
    DWORD drive, place, name, kind;
    for (drive = 0; drive < 6; drive++) {
        for (place = 0; place < 8; place++) {
            for (name = 0; name < 4; name++) {
                add_text("make.");
                add_number(drive);
                add('.');
                add_number(place);
                add('.');
                add_number(name);
                add('=');
                for (kind = 0; kind < 6; kind++) {
                    int got;
                    fill(parts[0]);
                    begin();
                    MAKE(parts[0], spell(pieces[0], DRIVES[drive]), spell(pieces[1], PLACES[place]), spell(pieces[2], NAMES[name]), spell(pieces[3], KINDS[kind]));
                    add_marks();
                    add_written(parts[0]);
                    fill(parts[0]);
                    begin();
                    got = MAKE_S(parts[0], 24, spell(pieces[0], DRIVES[drive]), spell(pieces[1], PLACES[place]), spell(pieces[2], NAMES[name]), spell(pieces[3], KINDS[kind]));
                    add_number((DWORD)got);
                    add_marks();
                    add_written(parts[0]);
                }
                finish();
            }
        }
    }
}

/* 装置・場所・名前・拡張子の組ごとに、入りきらない大きさから。 */
static void rooms(void) {
    static const char *const SETS[][4] = {{"c", "a", "f", "e"}, {"c", "a\\", "f", ".e"}, {"c", NULL, NULL, NULL}, {NULL, "ab", NULL, NULL}, {NULL, NULL, "fgh", NULL}, {NULL, NULL, NULL, "e"}, {NULL, NULL, NULL, NULL}, {"", "", "", ""}};
    DWORD set, size;
    for (set = 0; set < sizeof SETS / sizeof SETS[0]; set++) {
        for (size = 0; size < 12; size++) {
            int got;
            fill(parts[0]);
            begin();
            got = MAKE_S(parts[0], size, spell(pieces[0], SETS[set][0]), spell(pieces[1], SETS[set][1]), spell(pieces[2], SETS[set][2]), spell(pieces[3], SETS[set][3]));
            add_label("room", set, size);
            add_number((DWORD)got);
            add_marks();
            add_written(parts[0]);
            finish();
        }
    }
}

#endif

#ifndef MAKES
/* 二バイトの文字: 0x83 0x5C、0x81 0x2F は無く、0x83 0x2E も無いので、先行バイトの後ろの 0x5C と、先行バイトで終わる列を見る。 */
static void pages(void) {
    static const char *const LISTED[] = {"\x83\\a.b", "x\\\x83\\", "\x83:a", "x.\x83\\", "\x83/a", "\x83.a", "a\\\x83", "c:\x83\\\\\x83\\.\x83\\", "\xB1\\a", "x.\x83", "a.b.\x83", "\x83", "c:\x83", "a\\b.c\x83", "a.\x83\x83", "\x83\x83"};
    static const int CODES[] = {0, 932, 1252};
    DWORD at, code;
    for (code = 0; code < 3; code++) {
        _setmbcp(CODES[code]);
        for (at = 0; at < sizeof LISTED / sizeof LISTED[0]; at++) {
            clear_parts();
            spell(given_path, LISTED[at]);
            begin();
            SPLIT(given_path, parts[0], parts[1], parts[2], parts[3]);
            add_label("pages.split", (DWORD)CODES[code], at);
            add_marks();
            add_parts();
            clear_parts();
            begin();
            add_number((DWORD)SPLIT_S(given_path, parts[0], 24, parts[1], 24, parts[2], 24, parts[3], 24));
            add_marks();
            add_parts();
            finish();
        }
    }
    /* 先行バイトで終わる部分を、小さい入れ物へ。 */
    _setmbcp(932);
    for (at = 0; at < 2; at++) {
        for (code = 1; code < 4; code++) {
            clear_parts();
            spell(given_path, at == 0 ? "a\\\x83" : "x.\x83");
            begin();
            add_label("pages.sized", at, code);
            add_number((DWORD)SPLIT_S(given_path, parts[0], code, parts[1], code, parts[2], code, parts[3], code));
            add_marks();
            add_parts();
            finish();
        }
    }
    /* 先行バイトで終わる道は終わりの 0 の先まで読む。その先を決めて、部分の長さの数え方を見る。 */
    for (at = 0; at < 2; at++) {
        for (code = 3; code < 9; code++) {
            const char *seen = at == 0 ? "x.\x83\0\\y.z" : "\x83\0yz";
            DWORD i;
            for (i = 0; i < 10; i++) {
                given_path[i] = 0;
            }
            for (i = 0; i < (at == 0 ? 7u : 4u); i++) {
                given_path[i] = (UNIT)(unsigned char)seen[i];
            }
            clear_parts();
            begin();
            add_label("pages.over", at, code);
            add_number((DWORD)SPLIT_S(given_path, parts[0], code, parts[1], code, parts[2], code, parts[3], code));
            add_marks();
            add_parts();
            clear_parts();
            begin();
            SPLIT(given_path, parts[0], parts[1], parts[2], parts[3]);
            add_marks();
            add_parts();
            finish();
        }
    }
    _setmbcp(0);
}

#else
/* 二バイトの文字を含む場所を組み立てる。 */
static void makepages(void) {
    static const char *const PLACED[] = {"\x83\\", "x\x83\\", "\x83/", "\x83\\\\", "\x83", "\xB1\\"};
    static const int CODES[] = {0, 932, 1252};
    DWORD at, code;
    for (code = 0; code < 3; code++) {
        _setmbcp(CODES[code]);
        for (at = 0; at < sizeof PLACED / sizeof PLACED[0]; at++) {
            fill(parts[0]);
            begin();
            MAKE(parts[0], NULL, spell(pieces[1], PLACED[at]), spell(pieces[2], "f"), NULL);
            add_label("pages.make", (DWORD)CODES[code], at);
            add_marks();
            add_written(parts[0]);
            fill(parts[0]);
            begin();
            add_number((DWORD)MAKE_S(parts[0], 24, NULL, spell(pieces[1], PLACED[at]), spell(pieces[2], "f"), NULL));
            add_marks();
            add_written(parts[0]);
            finish();
        }
    }
    _setmbcp(0);
}
#endif

/* 使う値を用意して、四つの入れ物を書く。 */
static DWORD shown(int got) {
    add_parts();
    return (DWORD)got;
}

static UNIT *ready(const char *path) {
    clear_parts();
    return spell(given_path, path);
}

#define ALL parts[0], 8, parts[1], 8, parts[2], 8, parts[3], 8
#ifndef MAKES
ROW(split_null, (ready("c:a"), SPLIT(NULL, parts[0], parts[1], parts[2], parts[3]), shown(0)))
ROW(split_none, (SPLIT(ready("c:a"), NULL, NULL, NULL, NULL), shown(0)))
ROW(split_s_null, (ready("c:a"), shown(SPLIT_S(NULL, ALL))))
ROW(split_s_none, shown(SPLIT_S(ready("c:a"), NULL, 0, NULL, 0, NULL, 0, NULL, 0)))
ROW(split_s_drive_size, shown(SPLIT_S(ready("c:a"), NULL, 3, parts[1], 8, parts[2], 8, parts[3], 8)))
ROW(split_s_place_size, shown(SPLIT_S(ready("c:a"), parts[0], 8, NULL, 3, parts[2], 8, parts[3], 8)))
ROW(split_s_name_size, shown(SPLIT_S(ready("c:a"), parts[0], 8, parts[1], 8, NULL, 3, parts[3], 8)))
ROW(split_s_kind_size, shown(SPLIT_S(ready("c:a"), parts[0], 8, parts[1], 8, parts[2], 8, NULL, 3)))
ROW(split_s_drive_none, shown(SPLIT_S(ready("c:a"), parts[0], 0, parts[1], 8, parts[2], 8, parts[3], 8)))
ROW(split_s_kind_none, shown(SPLIT_S(ready("c:a"), parts[0], 8, parts[1], 8, parts[2], 8, parts[3], 0)))
ROW(split_s_null_kind_none, (ready("c:a"), shown(SPLIT_S(NULL, parts[0], 8, parts[1], 8, parts[2], 8, parts[3], 0))))
ROW(split_s_huge, shown(SPLIT_S(ready("c:a"), parts[0], 0xFFFFFFFFu, parts[1], 8, parts[2], 8, parts[3], 8)))

static const Case CASES[] = {
    NAMED(split_null), NAMED(split_none), NAMED(split_s_null), NAMED(split_s_none), NAMED(split_s_drive_size), NAMED(split_s_place_size),
    NAMED(split_s_name_size), NAMED(split_s_kind_size), NAMED(split_s_drive_none), NAMED(split_s_kind_none), NAMED(split_s_null_kind_none), NAMED(split_s_huge),
};
#else
ROW(make_null, (MAKE(NULL, given_path, NULL, NULL, NULL), 0))
ROW(make_s_null, MAKE_S(NULL, 8, given_path, NULL, NULL, NULL))
ROW(make_s_null_none, MAKE_S(NULL, 0, given_path, NULL, NULL, NULL))
ROW(make_s_none, (ready("c"), shown(MAKE_S(parts[0], 0, given_path, NULL, NULL, NULL))))
ROW(make_s_huge, (ready("c"), shown(MAKE_S(parts[0], 0xFFFFFFFFu, given_path, NULL, NULL, NULL))))

static const Case CASES[] = {
    NAMED(make_null), NAMED(make_s_null), NAMED(make_s_null_none), NAMED(make_s_none), NAMED(make_s_huge),
};
#endif

void entry(void) {
    void *watch;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    watch = AddVectoredExceptionHandler(1, noticed);
#ifndef MAKES
    splits();
    longs();
    pages();
#else
    makes();
    rooms();
    makepages();
#endif
    RemoveVectoredExceptionHandler(watch);
    run_cases(CASES, sizeof(CASES) / sizeof(CASES[0]));
    put(NAME ": end\r\n");
    ExitProcess(42);
}
