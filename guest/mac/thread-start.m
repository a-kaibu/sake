// `start` として書いた入口: カーネルが置いた形のスタックから引数を読み、`run` を呼んで `exit` する。試験は
// `LC_MAIN` の代わりに `LC_UNIXTHREAD` でここから始める。
__attribute__((objc_root_class))
@interface NSObject {
    void *isa;
}
@end
@interface Early : NSObject
@end

int printf(const char *, ...);
void exit(int) __attribute__((noreturn));

@implementation Early
+ (void)load { printf("load\n"); }
@end

__attribute__((used)) static void run(long argc, char **argv) {
    printf("start %ld %s\n", argc, argv[1]);
    exit(7);
}

__attribute__((naked)) int main(void) {
    __asm__("movq (%rsp), %rdi\n"
            "leaq 8(%rsp), %rsi\n"
            "andq $-16, %rsp\n"
            "call _run\n"
            "ud2\n");
}
