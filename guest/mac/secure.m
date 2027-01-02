// 暗号の乱数 (`SecRandomCopyBytes`)。
typedef unsigned long word;

extern int printf(const char *, ...);
extern int SecRandomCopyBytes(const void *, word, void *);
extern void *memset(void *, int, word);

int main(void) {
    unsigned char bytes[64];
    memset(bytes, 0, sizeof bytes);
    int status = SecRandomCopyBytes(0, 32, bytes);
    int filled = 0, beyond = 0;
    for (int i = 0; i < 32; i++) filled |= bytes[i];
    for (int i = 32; i < 64; i++) beyond |= bytes[i];
    printf("random %d %d %d\n", status, filled != 0, beyond);
    printf("none %d\n", SecRandomCopyBytes(0, 0, bytes));
    static unsigned char large[100000];
    printf("large %d\n", SecRandomCopyBytes(0, sizeof large, large));
    int tail = 0;
    for (int i = sizeof large - 16; i < sizeof large; i++) tail |= large[i];
    printf("tail %d\n", tail != 0);
    return 0;
}
