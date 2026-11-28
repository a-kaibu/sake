/*
 * 計算の縦断シナリオ (性能のゲートの代表): 関数の呼び出し・分岐・表を引くメモリのアクセスが多い
 * 計算 (再帰の整列、表を引く CRC32、バイトコードの解釈、連結リストの辿り) をして、結果を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

#define COUNT 6000u

static DWORD values[COUNT];
static DWORD crc_table[256];
static unsigned char buffer[0x4000];
static DWORD next_of[COUNT];

static DWORD seed = 12345u;

static DWORD random_word(void) {
    seed = seed * 1103515245u + 12345u;
    return seed >> 8;
}

static void swap(DWORD *a, DWORD *b) {
    DWORD t = *a;
    *a = *b;
    *b = t;
}

/* 再帰の整列 (中央の値を軸にする)。 */
static void sort(DWORD *items, int low, int high) {
    while (low < high) {
        DWORD pivot = items[low + (high - low) / 2];
        int i = low, j = high;
        while (i <= j) {
            while (items[i] < pivot) {
                i++;
            }
            while (items[j] > pivot) {
                j--;
            }
            if (i <= j) {
                swap(&items[i], &items[j]);
                i++;
                j--;
            }
        }
        if (j - low < high - i) {
            sort(items, low, j);
            low = i;
        } else {
            sort(items, i, high);
            high = j;
        }
    }
}

static void make_crc_table(void) {
    DWORD n, k, c;
    for (n = 0; n < 256; n++) {
        c = n;
        for (k = 0; k < 8; k++) {
            c = (c & 1u) ? 0xEDB88320u ^ (c >> 1) : c >> 1;
        }
        crc_table[n] = c;
    }
}

static DWORD crc32(const unsigned char *data, DWORD len) {
    DWORD c = 0xFFFFFFFFu, i;
    for (i = 0; i < len; i++) {
        c = crc_table[(c ^ data[i]) & 0xFFu] ^ (c >> 8);
    }
    return c ^ 0xFFFFFFFFu;
}

/* 小さなバイトコード: 積み上げ式の機械で、数え上げの繰り返しを解釈する。 */
enum { OP_PUSH, OP_ADD, OP_MUL, OP_DUP, OP_SWAP, OP_ROT, OP_DEC, OP_JNZ, OP_POP, OP_XOR, OP_HALT };

static DWORD interpret(const unsigned char *code, DWORD start) {
    DWORD stack[16];
    int top = 0;
    DWORD pc = 0;
    stack[top++] = 1;
    stack[top++] = start;
    for (;;) {
        unsigned char op = code[pc++];
        switch (op) {
        case OP_PUSH:
            stack[top++] = code[pc++];
            break;
        case OP_ADD:
            top--;
            stack[top - 1] += stack[top];
            break;
        case OP_MUL:
            top--;
            stack[top - 1] *= stack[top];
            break;
        case OP_DUP:
            stack[top] = stack[top - 1];
            top++;
            break;
        case OP_SWAP:
            swap(&stack[top - 1], &stack[top - 2]);
            break;
        case OP_ROT: {
            DWORD a = stack[top - 3];
            stack[top - 3] = stack[top - 2];
            stack[top - 2] = stack[top - 1];
            stack[top - 1] = a;
            break;
        }
        case OP_DEC:
            stack[top - 1]--;
            break;
        case OP_JNZ: {
            unsigned char target = code[pc++];
            if (stack[--top] != 0) {
                pc = target;
            }
            break;
        }
        case OP_POP:
            top--;
            break;
        case OP_XOR:
            top--;
            stack[top - 1] ^= stack[top];
            break;
        default:
            return stack[top - 1];
        }
    }
}

void entry(void) {
    /* 積み上げの [acc, n] で、acc = acc * 3 + (n ^ 5)、n = n - 1 を n が 0 になるまで繰り返す。 */
    static const unsigned char program[] = {
        /* 0 */ OP_DUP, OP_PUSH, 5, OP_XOR, /* [acc, n, n^5] */
        /* 4 */ OP_SWAP, OP_DEC,            /* [acc, n^5, n-1] */
        /* 6 */ OP_ROT, OP_PUSH, 3, OP_MUL, /* [n^5, n-1, acc*3] */
        /* 10 */ OP_ROT, OP_ADD,            /* [n-1, acc*3+(n^5)] */
        /* 12 */ OP_SWAP, OP_DUP, OP_JNZ, 0, /* [acc', n-1]、n-1 != 0 なら先頭へ */
        /* 16 */ OP_POP, OP_HALT,
    };
    DWORD i, sum, crc, steps, head, node, walked;

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("compute: start\r\n");

    for (i = 0; i < COUNT; i++) {
        values[i] = random_word();
    }
    sort(values, 0, (int)COUNT - 1);
    sum = 0;
    steps = 0;
    for (i = 1; i < COUNT; i++) {
        steps += values[i - 1] <= values[i];
        sum = sum * 33u + values[i];
    }
    line("sort.ordered", steps == COUNT - 1);
    line("sort.sum", sum);

    make_crc_table();
    for (i = 0; i < sizeof(buffer); i++) {
        buffer[i] = (unsigned char)random_word();
    }
    crc = 0;
    for (i = 0; i < 8; i++) {
        crc ^= crc32(buffer, sizeof(buffer));
        buffer[i] ^= (unsigned char)crc;
    }
    line("crc.value", crc);

    line("vm.value", interpret(program, 4000));

    /* 連結リスト: 無作為な順に並べた輪を辿る。 */
    for (i = 0; i < COUNT; i++) {
        next_of[i] = i;
    }
    for (i = COUNT - 1; i > 0; i--) {
        swap(&next_of[i], &next_of[random_word() % (i + 1)]);
    }
    head = next_of[0];
    node = head;
    walked = 0;
    sum = 0;
    do {
        sum = sum * 7u + node;
        node = next_of[node];
        walked++;
    } while (node != head && walked < 100000u);
    line("list.walked", walked);
    line("list.sum", sum);

    put("compute: done\r\n");
    ExitProcess(42);
}
