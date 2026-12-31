// ファイルの mmap (MAP_PRIVATE) を呼び、見える内容と失敗の答え、ファイルの終わりより後のページに触れた子の終わり方を書く。
#include "linux.h"

enum { SYS_fork_now = 2, SYS_waitpid_any = 114, SYS_unlink_name = 10, SYS_mmap_pages = 192 };
enum { PAGE = 4096, SIZE = 5000 };
enum { PROT_NONE = 0, PROT_READ = 1, PROT_WRITE = 2 };
enum { MAP_SHARED = 1, MAP_PRIVATE = 2, MAP_FIXED = 0x10, MAP_ANONYMOUS = 0x20 };

// mmap2: 6 番目の引数 (ページで数えた位置) は ebp で渡す。
__attribute__((noinline)) static word pages(const word *arguments) {
    word result;
    __asm__ volatile("push %%ebp\n push %%eax\n mov 20(%%eax), %%ebp\n mov 0(%%eax), %%ebx\n mov 4(%%eax), %%ecx\n mov 8(%%eax), %%edx\n mov 12(%%eax), %%esi\n mov 16(%%eax), %%edi\n mov $192, %%eax\n int $0x80\n pop %%ecx\n pop %%ebp" : "=a"(result) : "0"(arguments) : "ebx", "ecx", "edx", "esi", "edi", "memory");
    return result;
}

static word mapped(word at, word len, word prot, word flags, sword file, word page) {
    word arguments[6] = {at, len, prot, flags, (word)file, page};
    return pages(arguments);
}

// 番地を返す呼び出しは、失敗なら errno を書き、できれば ok とだけ書く (番地は実行ごとに違う)。
static void answered(const char *name, word at) {
    if (at >= (word)-4095) {
        hex(name, -at);
    } else {
        text(name);
        text(" ok\n");
    }
}

static void seen(const char *name, word at, word offset) {
    hex(name, *(volatile u8 *)(at + offset));
}

// 子に `at` を読ませる (`write` なら書かせる)。子が終わったシグナルを書く。
static void touched(const char *name, word at, int write) {
    sword child = call3(SYS_fork_now, 0, 0, 0);
    if (child == 0) {
        if (write) *(volatile u8 *)at = 1;
        else (void)*(volatile u8 *)at;
        leave(0);
    }
    int status = 0;
    if (call4(SYS_waitpid_any, (word)child, (word)&status, 0, 0) != child) leave(1);
    hex(name, (word)status & 0x7f);
}

static void write_at(sword file, word offset, const char *bytes, word length) {
    if (call3(19, (word)file, offset, 0) != (sword)offset) leave(3);
    if (call3(SYS_write, (word)file, (word)bytes, length) != (sword)length) leave(3);
}

// `/proc/self/maps` の、`mapped.tmp` を写した行の権限の欄を書く。
static void listed(void) {
    static char map[4096];
    sword from = call3(SYS_open, (word)"/proc/self/maps", 0, 0);
    sword length = call3(3, (word)from, (word)map, sizeof map);
    call3(6, (word)from, 0, 0);
    sword line = 0, perms = 0;
    for (sword at = 0; at < length; at++) {
        if (map[at] == ' ' && perms == line) perms = at + 1;
        if (map[at] == '.' && at + 4 <= length && map[at + 1] == 't' && map[at + 2] == 'm' && map[at + 3] == 'p') {
            call3(SYS_write, 1, (word)(map + perms), 4);
            text("\n");
        }
        if (map[at] == '\n') line = perms = at + 1;
    }
}

// 書けないように開いたファイルを分け合って写す。後の変更は写した所に見える。
static void shared(sword file) {
    sword reader = call3(SYS_open, (word)"mapped.tmp", 0, 0);
    answered("shared write only", mapped(0, PAGE, PROT_READ, MAP_SHARED, call3(SYS_open, (word)"mapped.tmp", 1, 0), 0));
    answered("shared writable", mapped(0, PAGE, PROT_READ | PROT_WRITE, MAP_SHARED, reader, 0));
    word view = mapped(0, 3 * PAGE, PROT_READ, MAP_SHARED, reader, 0);
    answered("shared", view);
    call3(6, (word)reader, 0, 0);
    listed();
    seen("shared first", view, 0);
    seen("shared after", view, SIZE);
    touched("shared past", view + 2 * PAGE, 0);
    write_at(file, 0, "x", 1);
    seen("changed", view, 0);
    write_at(file, 2 * PAGE + 10, "y", 1);
    seen("grown", view, 2 * PAGE + 10);
    seen("gap", view, SIZE + 100);
    touched("grown inside", view + 2 * PAGE, 0);
    hex("shrink", -(word)call3(93, (word)file, 100, 0));
    seen("kept", view, 50);
    seen("zeroed tail", view, 200);
    touched("shrunk past", view + PAGE, 0);
    hex("make writable", -(word)call3(SYS_mprotect, view, PAGE, PROT_READ | PROT_WRITE));
    hex("hide", -(word)call3(SYS_mprotect, view, PAGE, PROT_NONE));
    write_at(file, 50, "z", 1);
    touched("hidden", view, 0);
    hex("show", -(word)call3(SYS_mprotect, view, PAGE, PROT_READ));
    seen("shown again", view, 50);
    sword child = call3(SYS_fork_now, 0, 0, 0);
    if (child == 0) {
        write_at(file, 60, "c", 1);
        leave(0);
    }
    int status = 0;
    if (call4(SYS_waitpid_any, (word)child, (word)&status, 0, 0) != child) leave(1);
    seen("child wrote", view, 60);
    // 書けるように開いたファイルでも、書けない権限なら分け合って写せる。
    word writer = mapped(0, PAGE, PROT_READ, MAP_SHARED, file, 0);
    answered("shared by writer", writer);
    write_at(file, 70, "w", 1);
    seen("writer sees", writer, 70);
}

static u8 content[SIZE];

int start(word *stack) {
    drop_vdso(stack);
    for (u32 i = 0; i < SIZE; i++) content[i] = (u8)(i % 251 + 1);
    // O_RDWR | O_CREAT | O_TRUNC
    sword file = call3(SYS_open, (word)"mapped.tmp", 2 | 0100 | 01000, 0600);
    if (file < 0) return 2;
    if (call3(SYS_write, (word)file, (word)content, SIZE) != SIZE) return 3;

    word whole = mapped(0, 3 * PAGE, PROT_READ, MAP_PRIVATE, file, 0);
    answered("whole", whole);
    seen("first", whole, 0);
    seen("last", whole, SIZE - 1);
    seen("after", whole, SIZE);
    seen("page end", whole, 2 * PAGE - 1);
    touched("read past", whole + 2 * PAGE, 0);
    touched("write read-only", whole, 1);

    word second = mapped(0, 2 * PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE, file, 1);
    answered("second", second);
    seen("shifted", second, 0);
    *(volatile u8 *)second = 0xee;
    seen("written", second, 0);
    seen("file kept", whole, PAGE);
    touched("write past", second + PAGE, 1);

    word sealed = mapped(0, 3 * PAGE, PROT_NONE, MAP_PRIVATE, file, 0);
    answered("sealed", sealed);
    touched("sealed inside", sealed, 0);
    touched("sealed past", sealed + 2 * PAGE, 0);
    hex("unseal", -(word)call3(SYS_mprotect, sealed, 3 * PAGE, PROT_READ));
    seen("unsealed", sealed, PAGE);
    touched("unsealed past", sealed + 2 * PAGE, 0);

    word beyond = mapped(0, PAGE, PROT_READ, MAP_PRIVATE, file, 16);
    answered("beyond", beyond);
    touched("all past", beyond, 0);

    // ライブラリを読むのと同じに、広く取ってから一部を重ねる。
    word span = mapped(0, 6 * PAGE, PROT_READ, MAP_PRIVATE, file, 0);
    answered("span", span);
    answered("over file", mapped(span + 2 * PAGE, PAGE, PROT_READ, MAP_PRIVATE | MAP_FIXED, file, 1));
    answered("over zero", mapped(span + 3 * PAGE, PAGE, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0));
    seen("overlaid", span, 2 * PAGE);
    seen("zeroed", span, 3 * PAGE);
    hex("cut", -(word)call3(SYS_munmap, span + PAGE, PAGE, 0));
    seen("before cut", span, 0);
    touched("cut away", span + PAGE, 0);
    touched("span past", span + 4 * PAGE, 0);

    answered("no length", mapped(0, 0, PROT_READ, MAP_PRIVATE, file, 0));
    answered("no descriptor", mapped(0, PAGE, PROT_READ, MAP_PRIVATE, 99, 0));
    sword only_write = call3(SYS_open, (word)"mapped.tmp", 1, 0);
    answered("write only", mapped(0, PAGE, PROT_READ, MAP_PRIVATE, only_write, 0));
    sword directory = call3(SYS_open, (word)".", 0, 0);
    answered("directory", mapped(0, PAGE, PROT_READ, MAP_PRIVATE, directory, 0));

    shared(file);

    word empty_from = (word)call3(SYS_open, (word)"mapped.tmp", 2 | 01000, 0);
    word empty = mapped(0, PAGE, PROT_READ, MAP_PRIVATE, (sword)empty_from, 0);
    answered("empty", empty);
    touched("empty read", empty, 0);
    hex("unlink", -(word)call3(SYS_unlink_name, (word)"mapped.tmp", 0, 0));
    return 0;
}
