/*
 * 画素シェーダーの並べて実行する命令と、tex の他の二つのテクスチャの命令 (texcoord・texkill、ps_1_4 の texcrd) を測る Direct3D 8 の
 * ゲスト。作れる形を総当たりで書き、乱数で選んだ場面の画素の FNV-1a を書く。
 */
#include "d3d8scene.h"

#define SCENES 64u
#define WORDS 10u
#define CODE 64u
#define ENDING 0x0000FFFFu
#define COISSUE 0x40000000u
#define TEXCOORD 64u
#define TEXKILL 65u
#define TEX 66u

#define TEMP(n) (0x80000000u | (n))
#define ADDRESS(n) (0xB0000000u | (n))
#define INPUT(n) (0x90000000u | (n))
#define CONSTANT(n) (0xA0000000u | (n))
#define ALL 0x000F0000u
#define RGB 0x00070000u
#define ALPHA 0x00080000u
#define PLAIN 0x00E40000u

static DWORD code[CODE];
static DWORD emitted;

static const DWORD operations[][2] = {{1, 1}, {5, 2}, {8, 2}, {9, 2}, {4, 3}, {80, 3}, {88, 3}, {18, 3}};
static const DWORD masks[] = {ALL, RGB, ALPHA};

static void put_word(DWORD value) {
    code[emitted++] = value;
}

static DWORD made(void) {
    DWORD handle = 0;
    DWORD hr;
    put_word(ENDING);
    hr = call2(DEVICE8_CREATE_PIXEL_SHADER, (DWORD)code, (DWORD)&handle);
    if (hr == 0) {
        call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
    }
    return hr == 0;
}

static void load(DWORD minor, DWORD op, DWORD number) {
    put_word(op);
    put_word((minor == 4 ? TEMP(number) : ADDRESS(number)) | ALL);
    if (minor == 4) {
        put_word(ADDRESS(number) | PLAIN);
    }
}

static void move(DWORD to, DWORD from) {
    put_word(1);
    put_word(to);
    put_word(from);
}

/* 版 1.`minor` の始め: テクスチャを二つ読み、r0 と r1 を書く。 */
static void begin(DWORD minor) {
    emitted = 0;
    put_word(0xFFFF0100u | minor);
    load(minor, TEX, 0);
    load(minor, TEX, 1);
    move(TEMP(0) | ALL, INPUT(0) | PLAIN);
    move(TEMP(1) | ALL, INPUT(1) | PLAIN);
}

static void operation(DWORD pick, DWORD flag, DWORD to, DWORD first) {
    DWORD i;
    put_word(operations[pick][0] | flag);
    put_word(to);
    for (i = 0; i < operations[pick][1]; i++) {
        if (operations[pick][0] == 80 && i == 0) {
            put_word(TEMP(0) | (0xFFu << 16));
        } else {
            put_word((i == 0 ? first : i == 1 ? INPUT(1) : CONSTANT(0)) | PLAIN);
        }
    }
}

/* 版・一つ目の命令と書く印ごとに、並べられる二つ目の命令と書く印 (8 命令 × 3 印) をビットで書く。`other` は二つ目の書く一時。 */
static void pairs(void) {
    DWORD minor, other, first, mask, second, to;
    for (minor = 1; minor <= 4; minor++) {
        for (other = 0; other < 2; other++) {
            for (first = 0; first < COUNT(operations); first++) {
                for (mask = 0; mask < COUNT(masks); mask++) {
                    DWORD got[3];
                    got[0] = minor * 256 + other * 16 + mask;
                    got[1] = operations[first][0];
                    got[2] = 0;
                    for (second = 0; second < COUNT(operations); second++) {
                        for (to = 0; to < COUNT(masks); to++) {
                            begin(minor);
                            operation(first, 0, TEMP(0) | masks[mask], TEMP(1));
                            operation(second, COISSUE, TEMP(other) | masks[to], TEMP(1));
                            got[2] |= made() << (second * 3 + to);
                        }
                    }
                    d3d_words("pair", 0, got, 3);
                }
            }
        }
    }
}

/* 並べる印の位置と、組の数の上限と、書く前の値の読み方。 */
static void shapes(void) {
    DWORD minor, count, i;
    for (minor = 1; minor <= 4; minor++) {
        DWORD got[4];
        got[0] = minor;
        /* 最初の演算に印。 */
        emitted = 0;
        put_word(0xFFFF0100u | minor);
        put_word(1 | COISSUE);
        put_word(TEMP(0) | ALL);
        put_word(INPUT(0) | PLAIN);
        got[1] = made();
        /* 三つ並べる。 */
        begin(minor);
        operation(0, 0, TEMP(0) | RGB, TEMP(1));
        operation(0, COISSUE, TEMP(0) | ALPHA, TEMP(1));
        operation(0, COISSUE, TEMP(1) | ALPHA, TEMP(0));
        got[1] |= made() << 1;
        /* tex に印。 */
        emitted = 0;
        put_word(0xFFFF0100u | minor);
        load(minor, TEX, 0);
        load(minor, TEX | COISSUE, 1);
        move(TEMP(0) | ALL, INPUT(0) | PLAIN);
        got[1] |= made() << 2;
        /* 組だけで r0 を書き切る。 */
        emitted = 0;
        put_word(0xFFFF0100u | minor);
        move(TEMP(0) | RGB, INPUT(0) | PLAIN);
        operation(0, COISSUE, TEMP(0) | ALPHA, INPUT(1));
        got[1] |= made() << 3;
        /* 二つ目が、一つ目の書く前の値を読めない成分を読む。 */
        emitted = 0;
        put_word(0xFFFF0100u | minor);
        move(TEMP(0) | RGB, INPUT(0) | PLAIN);
        operation(0, COISSUE, TEMP(0) | ALPHA, TEMP(0));
        got[1] |= made() << 4;
        got[2] = 0;
        for (count = 1; count <= 10; count++) {
            begin(minor);
            for (i = 0; i < count; i++) {
                operation(0, 0, TEMP(0) | RGB, TEMP(1));
                operation(0, COISSUE, TEMP(0) | ALPHA, TEMP(1));
            }
            got[2] |= made() << count;
        }
        got[3] = 0;
        for (count = 1; count <= 6; count++) {
            begin(minor);
            for (i = 0; i < count; i++) {
                operation(6, 0, TEMP(0) | RGB, TEMP(1));
                operation(0, COISSUE, TEMP(0) | ALPHA, TEMP(1));
            }
            got[3] |= made() << count;
        }
        d3d_words("shape", 0, got, 4);
    }
}

/*
 * テクスチャの命令の形。ビット: 0 texcoord、1 texkill、2 texkill の後で読む、3 同じ番号の tex の後の texkill、4 texcoord の後で読む、
 * 5 番号の順が逆、6 演算の後の texkill、7 r# の texkill、8 番号を飛ばす、9 texcrd の .rgb、10 texcrd の後で .a を読む。
 */
static void textures_shapes(void) {
    DWORD minor, form;
    for (minor = 1; minor <= 4; minor++) {
        DWORD got[2];
        got[0] = minor;
        got[1] = 0;
        for (form = 0; form < 11; form++) {
            emitted = 0;
            put_word(0xFFFF0100u | minor);
            if (form == 0 || form == 4) {
                load(minor, TEXCOORD, 0);
                move(TEMP(0) | ALL, form == 4 ? (minor == 4 ? TEMP(0) : ADDRESS(0)) | PLAIN : INPUT(0) | PLAIN);
            } else if (form == 1 || form == 2) {
                put_word(TEXKILL);
                put_word(ADDRESS(0) | ALL);
                move(TEMP(0) | ALL, form == 2 ? ADDRESS(0) | PLAIN : INPUT(0) | PLAIN);
            } else if (form == 3) {
                load(minor, TEX, 0);
                put_word(TEXKILL);
                put_word(ADDRESS(0) | ALL);
                move(TEMP(0) | ALL, INPUT(0) | PLAIN);
            } else if (form == 5) {
                load(minor, TEX, 1);
                load(minor, TEX, 0);
                move(TEMP(0) | ALL, INPUT(0) | PLAIN);
            } else if (form == 6) {
                move(TEMP(0) | ALL, INPUT(0) | PLAIN);
                put_word(TEXKILL);
                put_word(ADDRESS(0) | ALL);
            } else if (form == 7) {
                move(TEMP(0) | ALL, INPUT(0) | PLAIN);
                put_word(TEXKILL);
                put_word(TEMP(0) | ALL);
            } else if (form == 8) {
                load(minor, TEX, 1);
                move(TEMP(0) | ALL, INPUT(0) | PLAIN);
            } else {
                put_word(TEXCOORD);
                put_word(TEMP(0) | RGB);
                put_word(ADDRESS(0) | PLAIN);
                move(TEMP(0) | ALPHA, form == 10 ? TEMP(0) | PLAIN : INPUT(0) | PLAIN);
            }
            got[1] |= made() << form;
        }
        d3d_words("texture_shape", 0, got, 2);
    }
}

static DWORD source(DWORD minor, DWORD readable) {
    static const DWORD swizzles[] = {0xE4, 0xE4, 0xE4, 0xFF};
    static const DWORD modifiers[] = {0, 0, 0, 0, 1, 2, 4, 6};
    DWORD pick = below(5);
    DWORD from = pick == 0   ? INPUT(below(2))
                 : pick == 1 ? CONSTANT(below(4))
                 : pick == 2 ? TEMP(below(2))
                             : (minor == 4 ? TEMP(below(2)) : ADDRESS(below(2)));
    /* texkill の番号は読まない。 */
    if (pick > 2 && minor != 4 && (readable >> (from & 1) & 1) == 0) {
        from = INPUT(below(2));
    }
    return from | (swizzles[below(COUNT(swizzles))] << 16) | (modifiers[below(COUNT(modifiers))] << 24);
}

static void arithmetic(DWORD minor, DWORD flag, DWORD to, DWORD mask, DWORD readable) {
    DWORD pick = below(minor == 1 ? COUNT(operations) - 2 : COUNT(operations));
    DWORD i;
    if (minor == 1 && operations[pick][0] == 9) {
        pick = 7;
    }
    put_word(operations[pick][0] | flag);
    put_word(to | mask | (rare(5) ? 1u << 20 : 0));
    for (i = 0; i < operations[pick][1]; i++) {
        DWORD from = source(minor, readable);
        if (operations[pick][0] == 80 && i == 0 && minor != 4) {
            from = TEMP(0) | (0xFFu << 16);
        }
        put_word(from);
    }
}

/* 版 1.`minor` の場面のシェーダー。テクスチャの命令は、番号ごとに tex・texcoord・texkill のどれか。 */
static void build(DWORD minor) {
    DWORD i, k, steps;
    DWORD readable = 0;
    emitted = 0;
    put_word(0xFFFF0100u | minor);
    for (k = 0; k < 4; k++) {
        if (k == 0 && rare(3)) {
            put_word(81);
            put_word(0xA00F0000u | below(4));
            for (i = 0; i < 4; i++) {
                put_word(bits(real(2.5f)));
            }
        }
    }
    for (i = 0; i < 2; i++) {
        DWORD kind = below(4);
        if (minor == 4) {
            if (kind == 0) {
                put_word(TEXCOORD);
                put_word(TEMP(i) | RGB);
                put_word(ADDRESS(i) | PLAIN);
            } else {
                load(minor, TEX, i);
            }
        } else if (kind == 0) {
            put_word(TEXKILL);
            put_word(ADDRESS(i) | ALL);
        } else {
            load(minor, kind == 1 ? TEXCOORD : TEX, i);
            readable |= 1u << i;
        }
    }
    move(TEMP(0) | ALL, INPUT(0) | PLAIN);
    move(TEMP(1) | ALL, INPUT(1) | PLAIN);
    if (minor == 4 && rare(3)) {
        put_word(TEXKILL);
        put_word(TEMP(below(2)) | ALL);
    }
    steps = 1 + below(3);
    for (i = 0; i < steps; i++) {
        DWORD to = i + 1 == steps ? TEMP(0) : TEMP(below(2));
        if (rare(3)) {
            arithmetic(minor, 0, to, ALL, readable);
        } else {
            arithmetic(minor, 0, to, RGB, readable);
            arithmetic(minor, COISSUE, rare(4) ? TEMP(below(2)) : to, ALPHA, readable);
        }
    }
    put_word(ENDING);
}

static void constants(void) {
    DWORD values[16];
    DWORD i;
    for (i = 0; i < 16; i++) {
        values[i] = bits(real(2.5f));
    }
    call3(DEVICE8_SET_PIXEL_SHADER_CONSTANT, 0, (DWORD)values, 4);
}

static void scene(DWORD number, DWORD minor) {
    DWORD list[MOST * WORDS];
    DWORD handle = 0;
    DWORD hr;
    DWORD i;
    VERTEX form;
    form.fvf = 0x2C4;
    form.words = WORDS;
    build(minor);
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
    for (i = 0; i < 2; i++) {
        stage(i, 11, i);
        stage(i, 13, 1 + below(3));
        stage(i, 14, 1 + below(3));
        stage(i, 16, 1 + below(2));
        stage(i, 17, 1 + below(2));
        stage(i, 24, 0);
        call2(DEVICE8_SET_TEXTURE, i, (DWORD)textures[below(TEXTURES)]);
    }
    /* 霧と反射の色の足し込みが、シェーダーの後にも掛かるか。 */
    render(29, rare(4));
    render(28, rare(4));
    render(34, word());
    vertices(list, &form, 6, rare(2));
    call1(DEVICE8_SET_VERTEX_SHADER, form.fvf);
    call1(DEVICE8_SET_PIXEL_SHADER, handle);
    call0(DEVICE8_BEGIN_SCENE);
    hr |= draw_up(4, 2, list, WORDS);
    call0(DEVICE8_END_SCENE);
    call1(DEVICE8_SET_PIXEL_SHADER, 0);
    call1(DEVICE8_DELETE_PIXEL_SHADER, handle);
    picture("ps", number, hr);
    SLOT(CALL0, target, SURFACE8_RELEASE)(target);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8psco");
    make_textures();
    pairs();
    shapes();
    textures_shapes();
    for (i = 0; i < 4 * SCENES; i++) {
        scene(i, 1 + i / SCENES);
    }
    for (i = 0; i < TEXTURES; i++) {
        SLOT(CALL0, textures[i], TEXTURE8_RELEASE)(textures[i]);
    }
    put("d3d8psco: end\r\n");
    ExitProcess(42);
}
