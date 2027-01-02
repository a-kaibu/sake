// libSystem の hash_create・hash_search と、asprintf・arc4random_uniform。
typedef unsigned long word;
typedef struct node { char *key; void *data; struct node *next; } node;
typedef struct { int size; node **buckets; } table;
extern int printf(const char *, ...);
extern table *hash_create(int);
extern void *hash_search(table *, char *, void *, void (*)(void *));
extern int asprintf(char **, const char *, ...);
extern unsigned arc4random_uniform(unsigned);
// (記録の元と違うのは、塊の大きさを聞かないことだけ。自前の malloc は macOS の大きさの区切りに合わせない)
static word malloc_size(const void *block) {
    (void)block;
    return 0;
}
extern int strcmp(const char *, const char *);
extern word strlen(const char *);
extern void free(void *);

static void *replaced;
static int times;
static void replace(void *old) {
    replaced = old;
    times++;
}

// (`found` が、どの番号の列の先頭にあるか。負の番号の列は、並びの前を読む)
static long place(table *t, void *found) {
    for (long i = -(long)t->size + 1; i < t->size; i++)
        if (t->buckets[i] == found) return i;
    return 100000;
}

int main(void) {
    int sizes[] = {0, 1, 2, 7, 97, 1000, -1, -100};
    for (word i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        table *t = hash_create(sizes[i]);
        if (!t) {
            printf("create %d null\n", sizes[i]);
            continue;
        }
        word empty = 0;
        for (int b = 0; b < t->size; b++) empty += !t->buckets[b];
        printf("create %d size %d empty %lu room %lu %lu\n", sizes[i], t->size, empty, malloc_size(t), malloc_size(t->buckets));
    }

    int sizes2[] = {97, 7, 1};
    const char *keys[] = {"", "a", "b", "ab", "ba", "abc", "hello", "Hello", "a much longer key that keeps going and going and going", "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz", "\xe3\x81\x82", "\x80", "\xff\xff\xff", "path/to/a/file.txt"};
    static char data[32][4];
    for (word s = 0; s < 3; s++) {
        table *t = hash_create(sizes2[s]);
        printf("== size %d\n", t->size);
        for (word k = 0; k < sizeof keys / sizeof keys[0]; k++) {
            static char key[128];
            word length = strlen(keys[k]);
            for (word c = 0; c <= length; c++) key[c] = keys[k][c];
            void *before = hash_search(t, key, 0, 0);
            void *made = hash_search(t, key, data[k], replace);
            node *n = made;
            printf("key %lu before %d place %ld", k, before != 0, place(t, made));
            printf(" own %d same %d data %d room %lu %lu", n->key != key, !strcmp(n->key, key), n->data == data[k], malloc_size(n), malloc_size(n->key));
            key[0] = '!';
            for (word c = 0; c <= length; c++) key[c] = keys[k][c];
            printf(" found %d\n", hash_search(t, key, 0, replace) == data[k]);
        }
        printf("called %d\n", times);
    }

    table *t = hash_create(3);
    static char one[] = "k", other[] = "l";
    static int x, y;
    hash_search(t, one, &x, replace);
    void *again = hash_search(t, one, &y, replace);
    printf("replace %d old %d new %d times %d\n", again == &y, replaced == &x, hash_search(t, one, 0, 0) == &y, times);
    again = hash_search(t, one, &x, 0);
    printf("no function %d new %d\n", again == &x, hash_search(t, one, 0, 0) == &x);
    printf("missing %d\n", hash_search(t, other, 0, replace) == 0);
    printf("missing twice %d\n", hash_search(t, other, 0, replace) == 0);

    static const char *const formats[] = {"", "x", "%s-%d", "%100d|"};
    for (word i = 0; i < 4; i++) {
        char *out = 0;
        int length = i == 2 ? asprintf(&out, formats[i], "abc", -5) : i == 3 ? asprintf(&out, formats[i], 7) : asprintf(&out, formats[i]);
        printf("asprintf %d [%s] room %lu\n", length, out, malloc_size(out));
        free(out);
    }
    char *big = 0;
    int length = asprintf(&big, "%5000s%s%s%s%s%s%s%s", "", "a", "b", "c", "d", "e", "f", "g");
    printf("asprintf %d %lu room %lu\n", length, strlen(big), malloc_size(big));

    printf("uniform %u %u\n", arc4random_uniform(0), arc4random_uniform(1));
    unsigned seen = 0, over = 0, high = 0;
    for (int i = 0; i < 10000; i++) {
        unsigned value = arc4random_uniform(5);
        if (value < 5) seen |= 1u << value;
        else over++;
        high |= arc4random_uniform(0xffffffffu) & 0x80000000u;
    }
    printf("below %u %u %u\n", seen, over, high != 0);
    return 0;
}
