/*
 * d2d1.dll の行列・三角関数・色空間の関数へ NULL の番地を渡したときの縦断シナリオ: 起きる例外の番号・読み書きの別・
 * 番地と、例外の前に書き終えていた結果。
 */
#include "seh.h"
#include "d2dmath.h"

#define HALF 0x3F000000u
#define UNTOUCHED 0x11111111u

static ExceptionRecord seen;
static DWORD first, second;
static Color color;

static int __cdecl catch_all(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    seen = *record;
    RtlUnwind(frame, NULL, NULL, 0);
    resume_at(frame);
}

static void sin_null(void) {
    D2D1SinCos(HALF, NULL, &second);
}
static void cos_null(void) {
    D2D1SinCos(HALF, &first, NULL);
}
static void rotate_null(void) {
    D2D1MakeRotateMatrix(HALF, 0, 0, NULL);
}
static void rotate_nan_null(void) {
    D2D1MakeRotateMatrix(0x7FC00000u, 0, 0, NULL);
}
static void skew_null(void) {
    D2D1MakeSkewMatrix(HALF, HALF, 0, 0, NULL);
}
static void invertible_null(void) {
    first = (DWORD)D2D1IsMatrixInvertible(NULL);
}
static void invert_null(void) {
    first = (DWORD)D2D1InvertMatrix(NULL);
}
static void source_null(void) {
    D2D1ConvertColorSpace(&color, 1, 2, NULL);
}
static void source_null_same(void) {
    D2D1ConvertColorSpace(&color, 1, 1, NULL);
}
static void source_null_other(void) {
    D2D1ConvertColorSpace(&color, 0, 1, NULL);
}

static void run(const char *name, void (*body)(void)) {
    /* 例外ハンドラの登録はスタックの上になければ、Windows はハンドラを呼ばない。 */
    Registration registration;
    DWORD i, escaped;
    first = UNTOUCHED;
    second = UNTOUCHED;
    seen.code = 0;
    seen.info[0] = 0;
    seen.info[1] = 0;
    for (i = 0; i < 4; i++) {
        color.c[i] = UNTOUCHED;
    }
    escaped = attempt(&registration, catch_all, body);
    put(name);
    line(".escaped", escaped);
    line("  code", seen.code);
    line("  kind", seen.info[0]);
    line("  address", seen.info[1]);
    line("  first", first);
    line("  second", second);
    for (i = 0; i < 4; i++) {
        line("  color", color.c[i]);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    run("sin", sin_null);
    run("cos", cos_null);
    run("rotate", rotate_null);
    run("rotate.nan", rotate_nan_null);
    run("skew", skew_null);
    run("invertible", invertible_null);
    run("invert", invert_null);
    run("source", source_null);
    run("source.same", source_null_same);
    run("source.other", source_null_other);
    ExitProcess(42);
}
