/*
 * 非局所の飛び越しの縦断シナリオ (msvcrt.dll の _setjmp3・longjmp):
 *
 * - setjmp は初めに 0 を返し、longjmp(buf, v) で v を返して戻る (v が 0 なら 1)。
 * - 深い呼び出しの中からも戻り、volatile の局所変数は longjmp の前の値のまま。
 * - 同じ jmp_buf へ何度も戻れる。入れ子の jmp_buf は内側から外側へ戻れる。
 * - jmp_buf の印は "VC20"、count 0 の後始末の関数は 0、SEH の登録は呼んだときの FS:[0]。
 */
#include "out.h"
#include "crt.h"

static jmp_buf outer;
static jmp_buf inner;
static int depth_reached;

static void dive(int depth, int value) {
    depth_reached = depth;
    if (depth == 50) {
        longjmp(outer, value);
    }
    dive(depth + 1, value);
}

static void inner_then_outer(void) {
    if (setjmp(inner) == 0) {
        longjmp(inner, 7);
    }
    longjmp(outer, 8);
}

static DWORD registration(void) {
    DWORD value;
    __asm__ volatile("movl %%fs:0, %0" : "=r"(value));
    return value;
}

void entry(void) {
    volatile int counter = 0;
    int result;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("jump: start\r\n");

    result = setjmp(outer);
    line("first", (DWORD)result);
    line("cookie", (DWORD)outer[8]);
    line("unwind", (DWORD)outer[9]);
    line("registration", (DWORD)((DWORD)outer[6] == registration()));
    counter = 0;
    result = setjmp(outer);
    counter++;
    if (counter < 4) {
        dive(0, counter == 3 ? 0 : 100 + counter);
    }
    line("returned", (DWORD)result);
    line("counter", (DWORD)counter);
    line("depth", (DWORD)depth_reached);

    result = setjmp(outer);
    if (result == 0) {
        inner_then_outer();
    }
    line("nested", (DWORD)result);

    put("jump: done\r\n");
    ExitProcess(42);
}
