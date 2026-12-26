/* ScriptJustify (幅の割り振り)・ScriptCPtoX・ScriptXtoCP (文字と位置の対応) の答えと、断る引数のゲスト。 */
#include "uspdecl.h"

static void positions(void) {
    static WORD visible[8], clusters[8];
    static int steps[8];
    int k, i;
    for (k = 0; k < 150; k++) {
        const int chars = 1 + (int)next(6);
        WORD analysis[2] = {5, 0};
        int glyphs = 0, x, total = 0;
        for (i = 0; i < chars; i++) {
            clusters[i] = (WORD)(i && next(4) == 0 ? clusters[i - 1] : glyphs);
            if (clusters[i] == glyphs) {
                glyphs += next(5) == 0 && glyphs + 2 < 8 && chars - i < 8 - glyphs - 1 ? 2 : 1;
            }
        }
        for (i = 0; i < glyphs; i++) {
            visible[i] = 0x12;
            steps[i] = (int)next(12);
            total += steps[i];
        }
        if (next(4) == 0) {
            analysis[0] |= 0x0C00;
            for (i = 0; i < chars; i++) {
                clusters[i] = (WORD)(glyphs - 1 - clusters[i]);
            }
        }
        digits(analysis[0], 4);
        put(" ");
        shorts(clusters, chars);
        row(steps, glyphs);
        for (i = -2; i <= chars + 1; i++) {
            int trailing;
            for (trailing = 0; trailing < 2; trailing++) {
                x = -77;
                if (ScriptCPtoX(i, trailing, chars, glyphs, clusters, visible, steps, analysis, &x) != 0) {
                    put("!");
                }
                number(x);
                put(trailing ? "," : "/");
            }
        }
        put(" ");
        for (i = -2; i < total + 3; i++) {
            int at = -77, trailing = -77;
            if (ScriptXtoCP(i, chars, glyphs, clusters, visible, steps, analysis, &at, &trailing) != 0) {
                put("!");
            }
            number(at);
            put(trailing ? "+" : ",");
        }
        put("\r\n");
    }
}

/* 塊の中に止まらない文字の種類 (SCRIPT_PROPERTIES の fNeedsCaretInfo) と、塊の始まりの印の無いグリフの、文字と位置の対応。 */
static void carets(void) {
    static const WORD KINDS[] = {14, 5, 12, 14};
    static WORD visible[8], clusters[8];
    static int steps[8];
    int k, i;
    for (k = 0; k < 160; k++) {
        const int chars = 1 + (int)next(6);
        WORD analysis[2] = {0, 0};
        int glyphs = 0, x, total = 0;
        analysis[0] = KINDS[k / 40];
        for (i = 0; i < chars; i++) {
            clusters[i] = (WORD)(i && next(3) == 0 ? clusters[i - 1] : glyphs);
            if (clusters[i] == glyphs) {
                glyphs += next(5) == 0 && glyphs + 2 < 8 && chars - i < 8 - glyphs - 1 ? 2 : 1;
            }
        }
        for (i = 0; i < glyphs; i++) {
            visible[i] = k >= 40 && next(3) == 0 ? 0x102 : 0x112;
            steps[i] = (int)next(12);
            total += steps[i];
        }
        if (next(4) == 0) {
            analysis[0] |= 0x0C00;
            for (i = 0; i < chars; i++) {
                clusters[i] = (WORD)(glyphs - 1 - clusters[i]);
            }
        }
        digits(analysis[0], 4);
        put(" ");
        shorts(clusters, chars);
        shorts(visible, glyphs);
        row(steps, glyphs);
        for (i = -1; i <= chars; i++) {
            int trailing;
            for (trailing = 0; trailing < 2; trailing++) {
                x = -77;
                if (ScriptCPtoX(i, trailing, chars, glyphs, clusters, visible, steps, analysis, &x) != 0) {
                    put("!");
                }
                number(x);
                put(trailing ? "," : "/");
            }
        }
        put(" ");
        for (i = -1; i < total + 2; i++) {
            int at = -77, trailing = -77;
            if (ScriptXtoCP(i, chars, glyphs, clusters, visible, steps, analysis, &at, &trailing) != 0) {
                put("!");
            }
            number(at);
            put("+");
            number(trailing);
            put(",");
        }
        put("\r\n");
    }
}

static void position_edges(void) {
    static const WORD analysis[2] = {5, 0};
    static const WORD clusters[1] = {0}, visible[1] = {0x12};
    static const int steps[1] = {8};
    int x = -7, at = -7, trailing = -7;
    ANSWER("cptox.no.chars", ScriptCPtoX(0, 0, 0, 0, clusters, visible, steps, analysis, &x));
    ANSWER("cptox.no.clusters", ScriptCPtoX(0, 0, 1, 1, NULL, visible, steps, analysis, &x));
    ANSWER("cptox.no.visible", ScriptCPtoX(0, 0, 1, 1, clusters, NULL, steps, analysis, &x));
    ANSWER("cptox.no.steps", ScriptCPtoX(0, 0, 1, 1, clusters, visible, NULL, analysis, &x));
    ANSWER("cptox.no.analysis", ScriptCPtoX(0, 0, 1, 1, clusters, visible, steps, NULL, &x));
    ANSWER("cptox.no.out", ScriptCPtoX(0, 0, 1, 1, clusters, visible, steps, analysis, NULL));
    ANSWER("cptox", ScriptCPtoX(0, 1, 1, 1, clusters, visible, steps, analysis, &x));
    shown(" x", &x, 1);
    ANSWER("xtocp.no.chars", ScriptXtoCP(4, 0, 0, clusters, visible, steps, analysis, &at, &trailing));
    ANSWER("xtocp.no.clusters", ScriptXtoCP(4, 1, 1, NULL, visible, steps, analysis, &at, &trailing));
    ANSWER("xtocp.no.visible", ScriptXtoCP(4, 1, 1, clusters, NULL, steps, analysis, &at, &trailing));
    ANSWER("xtocp.no.steps", ScriptXtoCP(4, 1, 1, clusters, visible, NULL, analysis, &at, &trailing));
    ANSWER("xtocp.no.analysis", ScriptXtoCP(4, 1, 1, clusters, visible, steps, NULL, &at, &trailing));
    ANSWER("xtocp.no.at", ScriptXtoCP(4, 1, 1, clusters, visible, steps, analysis, NULL, &trailing));
    ANSWER("xtocp.no.trailing", ScriptXtoCP(4, 1, 1, clusters, visible, steps, analysis, &at, NULL));
    ANSWER("xtocp", ScriptXtoCP(4, 1, 1, clusters, visible, steps, analysis, &at, &trailing));
    shown(" at", &at, 1);
    shown(" trailing", &trailing, 1);
}

static void justified(void) {
    static WORD visible[12];
    static int steps[12], wide[12];
    int k, i;
    for (k = 0; k < 750; k++) {
        const int count = 1 + (int)next(k < 500 ? 7 : 12), dx = (int)next(200) - 60, kashida = k % 5 - 1;
        for (i = 0; i < count; i++) {
            visible[i] = (WORD)(next(3) ? 0x112 : k < 650 ? 0x114 : 0x54);
            steps[i] = k < 600 ? (int)next(20) : (int)next(40) - 10;
            wide[i] = -77;
        }
        for (i = 0; i < count; i++) {
            put(visible[i] == 0x112 ? "a" : visible[i] == 0x114 ? "_" : "0");
        }
        put(" ");
        row(steps, count);
        number(dx);
        put(" ");
        if (ScriptJustify(visible, steps, count, dx, kashida, wide) != 0) {
            put("!");
        }
        row(wide, count);
        put("\r\n");
    }
}

static void justify_edges(void) {
    static const WORD visible[2] = {0x112, 0x112};
    static const int steps[2] = {8, 8};
    int wide[2] = {-7, -7};
    ANSWER("justify", ScriptJustify(visible, steps, 2, 5, 1, wide));
    shown(" wide", wide, 2);
    ANSWER("justify.no.glyphs", ScriptJustify(visible, steps, 0, 5, 1, wide));
    ANSWER("justify.negative", ScriptJustify(visible, steps, -1, 5, 1, wide));
    ANSWER("justify.no.visible", ScriptJustify(NULL, steps, 2, 5, 1, wide));
    ANSWER("justify.no.steps", ScriptJustify(visible, NULL, 2, 5, 1, wide));
    ANSWER("justify.no.out", ScriptJustify(visible, steps, 2, 5, 1, NULL));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    position_edges();
    justify_edges();
    positions();
    justified();
    carets();
    ExitProcess(42);
}
