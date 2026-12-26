/*
 * ps_1_4 の phase・texld・texcrd・bem を測る Direct3D 8 のゲスト。
 * 前半は CreatePixelShader が受ける形を、置き場所と引数の形ごとにビットで書く。後半は二つの段のある乱数の場面を描き、画素の FNV-1a を書く。
 */
#define SCENE_DUMP
#define SCENE_DUMP
#include "d3d8scene.h"

#define SCENES 120u
/* 変換した位置、色、反射の色、四成分の座標の組六つ。 */
#define WORDS 30u
#define FORM (0x004u | 0x040u | 0x080u | 0x600u | 0x0AAA0000u)
#define CODE 96u
#define ENDING 0x0000FFFFu
#define PHASE 0x0000FFFDu

#define TEMP(n) (0x80000000u | (n))
#define INPUT(n) (0x90000000u | (n))
#define CONSTANT(n) (0xA0000000u | (n))
#define ADDRESS(n) (0xB0000000u | (n))
#define ALL 0x000F0000u
#define PLAIN 0x00E40000u
/* .xyz と .xyw。 */
#define XYZ 0x00A40000u
#define XYW 0x00F40000u
/* 割る値の修飾 _dz と _dw。 */
#define DZ (9u << 24)
#define DW (10u << 24)

static DWORD code[CODE];
static DWORD emitted;

static void put_word(DWORD value) {
    code[emitted++] = value;
}

static void two(DWORD op, DWORD to, DWORD from) {
    put_word(op);
    put_word(to);
    put_word(from);
}

static void three(DWORD op, DWORD to, DWORD first, DWORD second) {
    put_word(op);
    put_word(to);
    put_word(first);
    put_word(second);
}

static void begin(void) {
    emitted = 0;
    put_word(0xFFFF0104u);
}

/* r0 を書いて閉じ、作れたかを答える。 */
static DWORD made(void) {
    DWORD handle = 0;
    DWORD hr;
    two(1, TEMP(0) | ALL, CONSTANT(0) | PLAIN);
    put_word(ENDING);
    hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
    if (hr == 0) {
        call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
    }
    return hr == 0;
}

static void row(const char *name, DWORD a, DWORD b, DWORD got) {
    DWORD words[3];
    words[0] = a;
    words[1] = b;
    words[2] = got;
    d3d_words(name, 0, words, 3);
}

/* 段の前 (0) か後 (1) かに置く。0 なら後ろに phase を置く。 */
static void open_phase(DWORD second) {
    begin();
    if (second) {
        put_word(PHASE);
    }
}

static void close_phase(DWORD second) {
    if (!second) {
        put_word(PHASE);
    }
}

/* texld (66) と texcrd (64) の引数の形。修飾 0 から 12 をビットで書く。元は t1 か r1 (前の段で texcrd した物)。 */
static void forms(void) {
    static const DWORD swizzles[] = {PLAIN, XYZ, XYW, 0x00000000u, 0x00E10000u};
    DWORD op, second, kind, swizzle, form;
    for (op = 0; op < 2; op++) {
        for (second = 0; second < 2; second++) {
            for (kind = 0; kind < 2; kind++) {
                for (swizzle = 0; swizzle < COUNT(swizzles); swizzle++) {
                    DWORD got = 0;
                    for (form = 0; form < 13; form++) {
                        DWORD from = (kind ? TEMP(1) : ADDRESS(1)) | swizzles[swizzle] | (form << 24);
                        begin();
                        if (second) {
                            two(64, TEMP(1) | 0x00070000u, ADDRESS(1) | XYZ);
                            put_word(PHASE);
                        }
                        two(op ? 64u : 66u, TEMP(2) | (op ? 0x00070000u : ALL), from);
                        close_phase(second);
                        got |= made() << form;
                    }
                    row("form", op * 1000 + second * 100 + kind * 10, swizzle, got);
                }
            }
        }
    }
}

/* 書く先と読む元の番号の組と、書き込みの印と修飾。 */
static void numbers(void) {
    static const DWORD masks[] = {0x000F0000u, 0x00070000u, 0x00030000u, 0x00080000u, 0x00010000u};
    DWORD op, to, from, mask;
    for (op = 0; op < 2; op++) {
        for (to = 0; to < 7; to++) {
            DWORD got = 0;
            for (from = 0; from < 7; from++) {
                begin();
                two(op ? 64u : 66u, TEMP(to) | (op ? 0x00070000u : ALL), ADDRESS(from) | (op ? XYZ : PLAIN));
                got |= made() << from;
            }
            row("number", op, to, got);
        }
        for (mask = 0; mask < COUNT(masks); mask++) {
            DWORD got = 0;
            DWORD modifier;
            for (modifier = 0; modifier < 4; modifier++) {
                begin();
                two(op ? 64u : 66u, TEMP(0) | masks[mask] | (modifier == 1 ? 1u << 20 : modifier == 2 ? 1u << 24 : modifier == 3 ? 0xFu << 24 : 0), ADDRESS(0) | (op ? XYZ : PLAIN));
                got |= made() << modifier;
            }
            row("mask", op, mask, got);
        }
    }
}

/* phase の置き方と、段をまたぐ読み書き。 */
static void phases(void) {
    DWORD count, i;
    DWORD got;
    /* 0: phase 二つ、1: 初めに phase、2: 終わりに phase、3: 同じ r# を同じ段で二度 texld、4: 演算の後の texld。 */
    for (i = 0; i < 5; i++) {
        begin();
        if (i == 0) {
            put_word(PHASE);
            put_word(PHASE);
        } else if (i == 1) {
            put_word(PHASE);
        } else if (i == 3) {
            two(66, TEMP(1) | ALL, ADDRESS(1) | PLAIN);
            two(66, TEMP(1) | ALL, ADDRESS(1) | PLAIN);
        } else if (i == 4) {
            two(1, TEMP(1) | ALL, CONSTANT(0) | PLAIN);
            two(66, TEMP(2) | ALL, ADDRESS(2) | PLAIN);
        }
        if (i == 2) {
            two(1, TEMP(0) | ALL, CONSTANT(0) | PLAIN);
            put_word(PHASE);
            put_word(ENDING);
            got = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&count) == 0;
        } else {
            got = made();
        }
        row("phase", i, 0, got);
    }
    /* 前の段で書いた r1 を、phase の後に読める成分。0 は .rgba、1 は .rgb、2 は .a。 */
    for (i = 0; i < 3; i++) {
        static const DWORD read[] = {0x000F0000u, 0x00070000u, 0x00080000u};
        begin();
        two(66, TEMP(1) | ALL, ADDRESS(1) | PLAIN);
        put_word(PHASE);
        two(1, TEMP(0) | read[i], TEMP(1) | PLAIN);
        row("kept", i, 0, made());
    }
    /* 段ごとの演算の数 (段の前、段の後) と、texld・texcrd の数。 */
    for (i = 0; i < 3; i++) {
        got = 0;
        for (count = 1; count <= 10; count++) {
            DWORD k;
            open_phase(i == 1);
            if (i < 2) {
                for (k = 0; k < count; k++) {
                    two(1, TEMP(1) | ALL, CONSTANT(0) | PLAIN);
                }
            } else {
                for (k = 0; k < count && k < 7; k++) {
                    two(66, TEMP(k % 6) | ALL, ADDRESS(k % 6) | PLAIN);
                }
            }
            close_phase(i == 1);
            got |= made() << count;
        }
        row("length", i, 0, got);
    }
    /* 前の段の texld・演算で書いた r# を、後の段の texld の元にする。書いていない r# も。 */
    for (i = 0; i < 4; i++) {
        begin();
        if (i == 1) {
            two(66, TEMP(1) | ALL, ADDRESS(1) | PLAIN);
        } else if (i == 2) {
            two(1, TEMP(1) | ALL, CONSTANT(0) | PLAIN);
        } else if (i == 3) {
            two(1, TEMP(1) | 0x00030000u, CONSTANT(0) | PLAIN);
        }
        put_word(PHASE);
        two(66, TEMP(2) | ALL, TEMP(1) | XYZ);
        row("source", i, 0, made());
    }
}

/* r1 と r2 を texcrd で書く。 */
static void written(void) {
    two(64, TEMP(1) | 0x00070000u, ADDRESS(1) | XYZ);
    two(64, TEMP(2) | 0x00070000u, ADDRESS(2) | XYZ);
}

/* bem (89): 書く先の番号と印、引数の種類、置く段。 */
static void bumps(void) {
    static const DWORD masks[] = {0x00030000u, 0x00070000u, 0x000F0000u};
    DWORD to, mask, second, first, last;
    for (second = 0; second < 2; second++) {
        for (to = 0; to < 6; to++) {
            for (mask = 0; mask < COUNT(masks); mask++) {
                DWORD got = 0;
                /* 引数の種類は r・v・c・t。ビットは first * 4 + last。 */
                for (first = 0; first < 4; first++) {
                    for (last = 0; last < 4; last++) {
                        begin();
                        written();
                        if (second) {
                            put_word(PHASE);
                        }
                        three(89, TEMP(to) | masks[mask], (first == 0 ? TEMP(1) : first == 1 ? INPUT(0) : first == 2 ? CONSTANT(0) : ADDRESS(0)) | PLAIN, (last == 0 ? TEMP(2) : last == 1 ? INPUT(1) : last == 2 ? CONSTANT(1) : ADDRESS(1)) | PLAIN);
                        close_phase(second);
                        got |= made() << (first * 4 + last);
                    }
                }
                row("bem", second * 100 + to, mask, got);
            }
        }
    }
}

/* 色の入力 v# を読める段と、texcrd の書く印と修飾の組、texkill の引数。 */
static void others(void) {
    static const DWORD masks[] = {0x00030000u, 0x00070000u, 0x00040000u};
    static const DWORD swizzles[] = {XYZ, XYW};
    DWORD second, mask, swizzle, form, number;
    for (second = 0; second < 2; second++) {
        open_phase(second);
        two(1, TEMP(1) | ALL, INPUT(0) | PLAIN);
        close_phase(second);
        row("input", second, 0, made());
    }
    for (mask = 0; mask < COUNT(masks); mask++) {
        for (swizzle = 0; swizzle < COUNT(swizzles); swizzle++) {
            DWORD got = 0;
            for (form = 0; form < 13; form++) {
                begin();
                two(64, TEMP(1) | masks[mask], ADDRESS(1) | swizzles[swizzle] | (form << 24));
                put_word(PHASE);
                got |= made() << form;
            }
            row("crd", mask, swizzle, got);
        }
    }
    for (second = 0; second < 2; second++) {
        DWORD got = 0;
        for (number = 0; number < 7; number++) {
            open_phase(second);
            two(64, TEMP(1) | 0x00070000u, ADDRESS(1) | XYZ);
            put_word(65);
            put_word(TEMP(number) | ALL);
            close_phase(second);
            got |= made() << number;
        }
        row("killr", second, 0, got);
        got = 0;
        for (number = 0; number < 7; number++) {
            open_phase(second);
            put_word(65);
            put_word(ADDRESS(number) | ALL);
            close_phase(second);
            got |= made() << number;
        }
        row("killt", second, 0, got);
    }
}

/* texkill の元と命令の順、texdepth。 */
static void orders(void) {
    DWORD number, second, i;
    DWORD got = 0;
    /* 前の段で書いた r1 と書いていない r# を、後の段の texkill で読む。 */
    for (number = 0; number < 6; number++) {
        begin();
        two(64, TEMP(1) | 0x00070000u, ADDRESS(1) | XYZ);
        put_word(PHASE);
        put_word(65);
        put_word(TEMP(number) | ALL);
        got |= made() << number;
    }
    row("killold", 0, 0, got);
    /* 0: texkill の後の texld、1: texkill の後の texcrd、2: 演算の後の texkill、3: texkill 二つ、4: 演算の枠の後の texkill の後の演算。 */
    for (second = 0; second < 2; second++) {
        for (i = 0; i < 4; i++) {
            open_phase(second);
            if (i == 2) {
                two(1, TEMP(1) | ALL, CONSTANT(0) | PLAIN);
            }
            put_word(65);
            put_word(ADDRESS(0) | ALL);
            if (i == 0) {
                two(66, TEMP(1) | ALL, ADDRESS(1) | PLAIN);
            } else if (i == 1) {
                two(64, TEMP(1) | 0x00070000u, ADDRESS(1) | XYZ);
            } else if (i == 3) {
                put_word(65);
                put_word(ADDRESS(0) | ALL);
            }
            close_phase(second);
            row("order", second, i, made());
        }
    }
    /* texdepth (87) の書く先と置く段。 */
    for (second = 0; second < 2; second++) {
        got = 0;
        for (number = 0; number < 6; number++) {
            open_phase(second);
            two(64, TEMP(number) | 0x00070000u, ADDRESS(1) | XYZ);
            put_word(87);
            put_word(TEMP(number) | ALL);
            close_phase(second);
            got |= made() << number;
        }
        row("depthnew", second, 0, got);
    }
    got = 0;
    for (number = 0; number < 6; number++) {
        begin();
        two(64, TEMP(number) | 0x00070000u, ADDRESS(1) | XYZ);
        put_word(PHASE);
        put_word(87);
        put_word(TEMP(number) | ALL);
        got |= made() << number;
    }
    row("depthold", 0, 0, got);
}

/* bem の枠の数、数の上限、引数の修飾と並び、texdepth の位置。 */
static void slots(void) {
    static const DWORD swizzles[] = {PLAIN, XYZ, 0x00000000u, 0x00FF0000u, 0x00040000u};
    DWORD count, i, argument, swizzle, form, got;
    got = 0;
    for (count = 0; count <= 9; count++) {
        begin();
        written();
        three(89, TEMP(0) | 0x00030000u, TEMP(1) | PLAIN, TEMP(2) | PLAIN);
        for (i = 0; i < count; i++) {
            two(1, TEMP(3) | ALL, CONSTANT(0) | PLAIN);
        }
        put_word(PHASE);
        got |= made() << count;
    }
    row("bemslots", 0, 0, got);
    begin();
    written();
    three(89, TEMP(0) | 0x00030000u, TEMP(1) | PLAIN, TEMP(2) | PLAIN);
    three(89, TEMP(3) | 0x00030000u, TEMP(1) | PLAIN, TEMP(2) | PLAIN);
    put_word(PHASE);
    row("bemtwice", 0, 0, made());
    begin();
    written();
    two(1, TEMP(3) | ALL, CONSTANT(0) | PLAIN);
    three(89, TEMP(0) | 0x00030000u, TEMP(1) | PLAIN, TEMP(2) | PLAIN);
    put_word(PHASE);
    row("bemtwice", 1, 0, made());
    for (argument = 0; argument < 2; argument++) {
        for (swizzle = 0; swizzle < COUNT(swizzles); swizzle++) {
            got = 0;
            for (form = 0; form < 9; form++) {
                DWORD from = swizzles[swizzle] | (form << 24);
                begin();
                written();
                three(89, TEMP(0) | 0x00030000u, TEMP(1) | (argument == 0 ? from : PLAIN), TEMP(2) | (argument == 1 ? from : PLAIN));
                put_word(PHASE);
                got |= made() << form;
            }
            row("bemsource", argument, swizzle, got);
        }
    }
    got = 0;
    for (form = 0; form < 8; form++) {
        static const DWORD results[] = {0, 1u << 20, 1u << 24, 2u << 24, 3u << 24, 0xFu << 24, 0xEu << 24, 0xDu << 24};
        begin();
        written();
        three(89, TEMP(0) | 0x00030000u | results[form], TEMP(1) | PLAIN, TEMP(2) | PLAIN);
        put_word(PHASE);
        got |= made() << form;
    }
    row("bemresult", 0, 0, got);
    for (i = 0; i < 2; i++) {
        begin();
        two(64, TEMP(5) | 0x00070000u, ADDRESS(1) | XYZ);
        put_word(PHASE);
        if (i == 0) {
            two(1, TEMP(1) | ALL, CONSTANT(0) | PLAIN);
            put_word(87);
            put_word(TEMP(5) | ALL);
        } else {
            put_word(87);
            put_word(TEMP(5) | ALL);
            two(1, TEMP(1) | 0x00070000u, TEMP(5) | PLAIN);
        }
        row("depthorder", i, 0, made());
    }
}

/* 段の前の、座標を読む引数。 */
static DWORD coordinate(DWORD stage) {
    DWORD shape = below(3);
    return ADDRESS(stage) | (shape == 0 ? XYZ : shape == 1 ? XYW : XYW | DW);
}

/* 二つの段のある乱数のシェーダー。 */
static void build(void) {
    DWORD i, use_bem, k;
    static const DWORD arithmetic[] = {2, 5, 3};
    begin();
    for (i = 0; i < 3; i++) {
        DWORD from = coordinate(below(6));
        if (rare(3)) {
            two(64, TEMP(i) | ((from & DW) ? 0x00030000u : 0x00070000u), (from & DW) ? from : (from & 0xF000FFFFu) | XYZ);
            if (from & DW) {
                /* .rg だけを書いた r# の青を書く。 */
                two(1, TEMP(i) | 0x00040000u, CONSTANT(below(4)) | PLAIN);
            }
        } else {
            two(66, TEMP(i) | ALL, from);
        }
    }
    use_bem = rare(2);
    if (use_bem) {
        three(89, TEMP(0) | 0x00030000u, TEMP(1) | PLAIN, TEMP(2) | PLAIN);
    } else {
        three(arithmetic[below(3)], TEMP(0) | 0x00070000u, TEMP(rare(2)) | PLAIN, CONSTANT(below(4)) | PLAIN);
    }
    put_word(PHASE);
    for (k = 3; k < 6; k++) {
        DWORD kind = below(3);
        if (kind == 0) {
            two(66, TEMP(k) | ALL, TEMP(below(3) == 0 ? 0 : rare(2)) | XYZ | (rare(3) ? DZ : 0));
        } else if (kind == 1) {
            two(66, TEMP(k) | ALL, ADDRESS(k) | XYZ);
        } else {
            two(64, TEMP(k) | 0x00070000u, ADDRESS(below(6)) | XYZ);
        }
    }
    three(arithmetic[below(3)], TEMP(0) | 0x00070000u, TEMP(3) | PLAIN, TEMP(4) | PLAIN);
    two(1, TEMP(0) | 0x00080000u, (rare(2) ? TEMP(rare(2) ? 3 : 5) : INPUT(below(2))) | (rare(2) ? 0x00AA0000u : 0x00550000u));
    if (rare(2)) {
        three(5, TEMP(0) | 0x00070000u, TEMP(0) | PLAIN, (rare(2) ? TEMP(5) : INPUT(below(2))) | PLAIN);
    }
    put_word(ENDING);
}

static void corners(DWORD *into) {
    DWORD i, k;
    for (i = 0; i < 6; i++) {
        *into++ = bits(real(16) + 12);
        *into++ = bits(real(16) + 12);
        *into++ = bits(real(0.5f) + 0.5f);
        *into++ = bits(rare(2) ? 1.0f : real(0.75f) + 1.0f);
        *into++ = word();
        *into++ = word();
        for (k = 0; k < 24; k++) {
            *into++ = bits(k % 4 == 0 || k % 4 == 1 ? real(1.5f) : real(0.75f) + 1.25f);
        }
    }
}

static void constants(void) {
    DWORD values[16];
    DWORD i;
    for (i = 0; i < 16; i++) {
        values[i] = bits(real(1.0f));
    }
    call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 0, (DWORD)values, 4);
}

static void scene(DWORD number) {
    DWORD list[6 * WORDS];
    DWORD handle = 0;
    DWORD hr;
    DWORD i;
    build();
    d3d_words("code", number, code, emitted);
    hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
    if (hr != 0) {
        d3d_words("refused", hr, &number, 1);
        return;
    }
    hr = aim(target_formats[below(COUNT(target_formats))], NULL);
    hr |= clear(1, word(), ONE, 0);
    usual_states();
    constants();
    for (i = 0; i < 6; i++) {
        DWORD state;
        stage(i, 11, rare(2) ? i : below(6));
        stage(i, 13, 1 + below(3));
        stage(i, 14, 1 + below(3));
        stage(i, 16, 1 + below(2));
        stage(i, 17, 1 + below(2));
        stage(i, 24, 0);
        for (state = 7; state <= 10; state++) {
            stage(i, state, bits(real(1)));
        }
        call2(DEVICE8_SET_TEXTURE, i, (DWORD)textures[below(TEXTURES)]);
    }
    corners(list);
    call1(DEVICE8_SET_VERTEX_SHADER, FORM);
    call1(DEVICE8_SET_PIXEL_SHADER, handle);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(4, 2, list, WORDS);
    call0(DEVICE8_END_SCENE);
    call1(DEVICE8_SET_PIXEL_SHADER, 0);
    call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
    picture("ps", number, hr);
    if (number == 39) {
        for (i = 0; i < 2; i++) {
            code[emitted - 1] = 1;
            code[emitted] = TEMP(0) | 0x00070000u;
            code[emitted + 1] = TEMP(i == 0 ? 1 : 5) | PLAIN;
            code[emitted + 2] = ENDING;
            hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
            hr |= clear(1, 0, ONE, 0);
            call1(DEVICE8_SET_PIXEL_SHADER, handle);
            call0(DEVICE8_BEGIN_SCENE);
            hr |= draw_up(4, 2, list, WORDS);
            call0(DEVICE8_END_SCENE);
            call1(DEVICE8_SET_PIXEL_SHADER, 0);
            call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
            picture("half", i, hr);
        }
    }
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8ps14");
    forms();
    numbers();
    phases();
    bumps();
    others();
    orders();
    slots();
    make_textures();
    for (i = 0; i < SCENES; i++) {
        scene(i);
    }
    put("d3d8ps14: end\r\n");
    ExitProcess(42);
}
