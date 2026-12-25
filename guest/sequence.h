/*
 * 乱数で作った呼び出しの列を当て、実機の Windows の記録と sake を比べるゲストの、どの DLL にも共通の部分。
 * 使い方は docs/sequence.md。
 *
 * 使う側は、このヘッダより前に、一手の型 `OP`、一つの列の手の数 `STEPS`、出力を溜める量 `OUT_HELD` を決める。続けて次の五つを書く。
 * 書き忘れるとコンパイルできない。
 */
#ifndef SAKE_GUEST_SEQUENCE_H
#define SAKE_GUEST_SEQUENCE_H

#ifndef OUT_HELD
#error "OUT_HELD を、最初のヘッダより前で決める"
#endif

#include "out.h"

/* 次の一手を乱数だけから決める。物の今の様子を見ない。見ると、手を抜いたときに残りの手の意味が変わり、縮められない。 */
static void plan(OP *op);
/* 一手を当て、その答えを put で書く。物は番号で指す。 */
static void run(const OP *op);
/* 一手の後に読める状態を全て書き、行を終える。 */
static void all(void);
/* 作り立ての物を用意する。 */
static void fresh(void);
/* 残った物を全て手放す。 */
static void drop(void);

static OP ops[STEPS];
/* 縮める途中で残している手。 */
static unsigned char kept[STEPS];

/* 乱数 (線形合同法の上の桁)。 */
static DWORD seed = 20251225;

static inline DWORD roll(DWORD sides) {
    seed = seed * 1664525 + 1013904223;
    return (seed >> 16) % sides;
}

/* 一つの列を決める。 */
static inline void plan_all(void) {
    DWORD i;
    for (i = 0; i < sizeof ops; i++) {
        ((unsigned char *)ops)[i] = 0;
    }
    for (i = 0; i < STEPS; i++) {
        plan(&ops[i]);
        kept[i] = 1;
    }
}

static inline void begin(const char *name) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(name);
    put(": start\r\n");
    put_held();
}

static inline __declspec(noreturn) void finish(const char *name) {
    put(name);
    put(": end\r\n");
    put_held();
    ExitProcess(42);
}

/* 別々の列を `rounds` 本、それぞれ作り立ての物へ当て、一手ごとに書く。 */
static inline void play(DWORD rounds) {
    DWORD round, i;
    for (round = 0; round < rounds; round++) {
        plan_all();
        fresh();
        put_held();
        for (i = 0; i < STEPS; i++) {
            run(&ops[i]);
            all();
            put_held();
        }
        drop();
        put_held();
    }
}

/* 初めの `many` 手のうち残している手を作り立ての物へ当て、初めて `wrong` が真になった手の次の番号を返す。ならなければ 0。 */
static inline DWORD breaks(DWORD many, BOOL (*wrong)(void), BOOL shown) {
    DWORD i, at = 0;
    fresh();
    held_used = 0;
    for (i = 0; i < many && at == 0; i++) {
        if (kept[i]) {
            run(&ops[i]);
            if (shown) {
                all();
                put_held();
            }
            held_used = 0;
            at = wrong() ? i + 1 : 0;
        }
    }
    drop();
    held_used = 0;
    return at;
}

/* `from` から `size` 手を抜く。抜いても `wrong` が真になるなら抜いたままにして、真を返す。 */
static inline BOOL without(DWORD from, DWORD size, DWORD many, BOOL (*wrong)(void)) {
    unsigned char old[STEPS];
    DWORD i;
    BOOL any = FALSE;
    for (i = from; i < many && i < from + size; i++) {
        old[i] = kept[i];
        any = any || kept[i];
        kept[i] = 0;
    }
    if (any && breaks(many, wrong, FALSE)) {
        return TRUE;
    }
    for (i = from; i < many && i < from + size; i++) {
        kept[i] = old[i];
    }
    return FALSE;
}

/*
 * 別々の列を `rounds` 本試し、`wrong` が真になる列を、どの一手を抜いても真にならなくなるまで縮めて書く。
 * 縮めるのはこのプロセスの中なので、実機で走らせれば実機の答えで縮む。
 */
static inline void shrink(DWORD rounds, BOOL (*wrong)(void)) {
    DWORD round, many, size, i;
    BOOL again;
    for (round = 0; round < rounds; round++) {
        plan_all();
        many = breaks(STEPS, wrong, FALSE);
        if (many == 0) {
            continue;
        }
        put("shrunk ");
        put_hex(round);
        put("\r\n");
        put_held();
        for (size = many / 2; size > 1; size /= 2) {
            for (i = 0; i < many; i += size) {
                without(i, size, many, wrong);
            }
        }
        do {
            again = FALSE;
            for (i = 0; i < many; i++) {
                again = without(i, 1, many, wrong) || again;
            }
        } while (again);
        breaks(many, wrong, TRUE);
    }
}

#endif
