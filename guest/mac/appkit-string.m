// What a mutable string does when appended to and edited, what the ranged searches and substrings of a string
// answer, how path components are joined, and which holders keep a copy of a mutable string. Declares what it
// uses; needs no SDK header.
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
typedef struct _NSRange {
    NSUInteger location;
    NSUInteger length;
} NSRange;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
@end
@interface NSString : NSObject
+ (instancetype)stringWithUTF8String:(const char *)text;
- (instancetype)initWithString:(NSString *)other;
- (const char *)UTF8String;
- (NSUInteger)length;
- (NSUInteger)hash;
- (BOOL)isEqual:(id)other;
- (BOOL)isEqualToString:(NSString *)other;
- (NSString *)substringWithRange:(NSRange)range;
- (NSString *)substringFromIndex:(NSUInteger)from;
- (NSString *)substringToIndex:(NSUInteger)to;
- (NSRange)rangeOfString:(NSString *)part;
- (NSRange)rangeOfString:(NSString *)part options:(NSUInteger)options;
- (NSString *)stringByAppendingString:(NSString *)other;
- (NSString *)stringByAppendingPathComponent:(NSString *)part;
- (id)mutableCopy;
- (id)copy;
@end
@interface NSMutableString : NSString
+ (instancetype)string;
+ (instancetype)stringWithCapacity:(NSUInteger)capacity;
+ (instancetype)stringWithString:(NSString *)other;
- (void)appendString:(NSString *)other;
- (void)appendFormat:(NSString *)format, ...;
- (void)setString:(NSString *)other;
- (void)insertString:(NSString *)other atIndex:(NSUInteger)at;
- (void)deleteCharactersInRange:(NSRange)range;
- (void)replaceCharactersInRange:(NSRange)range withString:(NSString *)other;
- (NSUInteger)replaceOccurrencesOfString:(NSString *)part withString:(NSString *)other options:(NSUInteger)options range:(NSRange)range;
@end
@interface NSArray : NSObject
+ (instancetype)arrayWithObject:(id)object;
- (id)objectAtIndex:(NSUInteger)index;
@end
@interface NSDictionary : NSObject
- (id)objectForKey:(id)key;
@end
@interface NSMutableDictionary : NSDictionary
+ (instancetype)dictionary;
- (void)setObject:(id)object forKey:(id)key;
@end
@interface NSUserDefaults : NSObject
+ (NSUserDefaults *)standardUserDefaults;
- (NSString *)stringForKey:(NSString *)key;
- (void)setObject:(id)value forKey:(NSString *)key;
- (void)removeObjectForKey:(NSString *)key;
@end

int printf(const char *, ...);
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);

static NSString *text(const char *bytes) {
    return [NSString stringWithUTF8String:bytes];
}

static NSRange range(NSUInteger location, NSUInteger length) {
    NSRange made = {location, length};
    return made;
}

static void show(const char *what, NSString *string) {
    printf("%s [%s] %lu\n", what, [string UTF8String], [string length]);
}

int main(void) {
    void *pool = objc_autoreleasePoolPush();
    NSMutableString *made = [NSMutableString string];
    show("string", made);
    [made appendString:text("abc")];
    show("append", made);
    [made appendString:made];
    show("append itself", made);
    [made appendFormat:text("-%d-%@-%s"), 42, text("x"), "y"];
    show("format", made);
    [made setString:text("hello world")];
    show("set", made);
    [made insertString:text("[") atIndex:0];
    [made insertString:text("]") atIndex:[made length]];
    show("insert", made);
    [made deleteCharactersInRange:range(0, 1)];
    show("delete", made);
    [made replaceCharactersInRange:range(0, 5) withString:text("HOWDY!")];
    show("replace", made);
    show("capacity", [NSMutableString stringWithCapacity:8]);
    show("with", [NSMutableString stringWithString:text("seed")]);
    show("init", [[NSMutableString alloc] initWithString:text("born")]);

    static const char *const parts[][3] = {
        {"aaaa", "aa", "b"}, {"aaaaa", "aa", "b"}, {"abcABCabc", "abc", "z"}, {"banana", "a", "aa"}, {"banana", "x", "y"},
        {"banana", "", "y"}, {"", "a", "b"}, {"banana", "na", ""}, {"\xc3\x80" "b\xc3\xa0", "\xc3\xa0", "!"},
    };
    static const NSUInteger options[] = {0, 1, 4, 5, 8, 9, 12, 2};
    for (int at = 0; at < 9; at++) {
        for (int way = 0; way < 8; way++) {
            NSMutableString *subject = [NSMutableString stringWithString:text(parts[at][0])];
            NSUInteger count = [subject replaceOccurrencesOfString:text(parts[at][1]) withString:text(parts[at][2]) options:options[way] range:range(0, [subject length])];
            NSRange found = [text(parts[at][0]) rangeOfString:text(parts[at][1]) options:options[way]];
            printf("find %d %lu: %lu [%s] at %lu %lu\n", at, options[way], count, [subject UTF8String], found.location, found.length);
        }
    }
    NSMutableString *inside = [NSMutableString stringWithString:text("aaaaaa")];
    NSUInteger count = [inside replaceOccurrencesOfString:text("a") withString:text("b") options:0 range:range(2, 3)];
    printf("inside %lu [%s]\n", count, [inside UTF8String]);
    NSRange plain = [text("banana") rangeOfString:text("na")];
    printf("plain %lu %lu\n", plain.location, plain.length);

    show("sub", [text("abcdef") substringWithRange:range(1, 3)]);
    show("sub empty", [text("abcdef") substringWithRange:range(6, 0)]);
    show("from", [text("abcdef") substringFromIndex:4]);
    show("from end", [text("abcdef") substringFromIndex:6]);
    show("to", [text("abcdef") substringToIndex:2]);
    show("to zero", [text("abcdef") substringToIndex:0]);

    static const char *const paths[][2] = {
        {"a", "b"}, {"a/", "b"}, {"a", "/b"}, {"a/", "/b"}, {"", "b"}, {"/", "b"}, {"a", ""}, {"a//b//", "c//d/"},
        {"/", ""}, {"", ""}, {"//", "/"}, {"a/", ""}, {"/usr", "lib"}, {"~", "x"}, {".", ".."},
    };
    for (int at = 0; at < 15; at++) {
        NSString *joined = [text(paths[at][0]) stringByAppendingPathComponent:text(paths[at][1])];
        printf("path %d [%s]\n", at, [joined UTF8String]);
    }

    NSMutableString *shared = [NSMutableString stringWithString:text("before")];
    NSString *fixed = text("before");
    printf("equal %d %d %d %d\n", [shared isEqual:fixed], [fixed isEqual:shared], [shared isEqualToString:fixed], [shared hash] == [fixed hash]);
    NSString *copied = [shared copy];
    NSMutableString *again = [fixed mutableCopy];
    NSArray *list = [NSArray arrayWithObject:shared];
    NSMutableDictionary *map = [NSMutableDictionary dictionary];
    [map setObject:text("value") forKey:shared];
    [map setObject:shared forKey:text("object")];
    NSUserDefaults *defaults = [NSUserDefaults standardUserDefaults];
    [defaults setObject:shared forKey:text("sakeString")];
    NSString *joined = [shared stringByAppendingString:text("")];
    [shared appendString:text(" after")];
    [again appendString:text("!")];
    show("shared", shared);
    show("fixed", fixed);
    show("copied", copied);
    show("again", again);
    show("joined", joined);
    show("listed", [list objectAtIndex:0]);
    show("mapped", [map objectForKey:text("object")]);
    show("by old key", [map objectForKey:text("before")]);
    printf("by new key %d\n", [map objectForKey:text("before after")] != 0);
    show("stored", [defaults stringForKey:text("sakeString")]);
    [defaults removeObjectForKey:text("sakeString")];
    objc_autoreleasePoolPop(pool);
    return 0;
}
