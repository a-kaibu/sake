// What the standard user defaults answer: registered values against set ones, what each typed reader makes of
// a string and a number, removing, and what registerDefaults: does again. Declares what it uses; needs no SDK
// header. It removes its own keys first, so that a second run answers as the first.
typedef long NSInteger;
typedef unsigned long NSUInteger;
typedef signed char BOOL;
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
@end
@interface NSString : NSObject
+ (instancetype)stringWithUTF8String:(const char *)text;
- (const char *)UTF8String;
@end
@interface NSNumber : NSObject
+ (instancetype)numberWithInt:(int)value;
+ (instancetype)numberWithBool:(BOOL)value;
+ (instancetype)numberWithDouble:(double)value;
- (NSString *)stringValue;
@end
@interface NSArray : NSObject
+ (instancetype)arrayWithObjects:(id)first, ...;
- (NSUInteger)count;
- (id)objectAtIndex:(NSUInteger)index;
@end
@interface NSDictionary : NSObject
+ (instancetype)dictionaryWithObject:(id)object forKey:(id)key;
- (NSUInteger)count;
- (id)objectForKey:(id)key;
@end
@interface NSMutableDictionary : NSDictionary
+ (instancetype)dictionary;
- (void)setObject:(id)object forKey:(id)key;
@end
@interface NSUserDefaults : NSObject
+ (NSUserDefaults *)standardUserDefaults;
- (void)registerDefaults:(NSDictionary *)values;
- (id)objectForKey:(NSString *)key;
- (NSString *)stringForKey:(NSString *)key;
- (NSArray *)arrayForKey:(NSString *)key;
- (NSDictionary *)dictionaryForKey:(NSString *)key;
- (BOOL)boolForKey:(NSString *)key;
- (NSInteger)integerForKey:(NSString *)key;
- (float)floatForKey:(NSString *)key;
- (double)doubleForKey:(NSString *)key;
- (void)setObject:(id)value forKey:(NSString *)key;
- (void)setBool:(BOOL)value forKey:(NSString *)key;
- (void)setInteger:(NSInteger)value forKey:(NSString *)key;
- (void)setFloat:(float)value forKey:(NSString *)key;
- (void)setDouble:(double)value forKey:(NSString *)key;
- (void)removeObjectForKey:(NSString *)key;
- (BOOL)synchronize;
@end

int printf(const char *, ...);
void *objc_autoreleasePoolPush(void);
void objc_autoreleasePoolPop(void *pool);

static NSString *text(const char *bytes) {
    return [NSString stringWithUTF8String:bytes];
}

static const char *said(NSString *string) {
    return string ? [string UTF8String] : "(nil)";
}

static void read(NSUserDefaults *defaults, const char *key) {
    NSString *name = text(key);
    printf("%s object %d string [%s] bool %d integer %ld float %.9g double %.17g array %d dictionary %d\n", key,
           [defaults objectForKey:name] != 0, said([defaults stringForKey:name]), [defaults boolForKey:name],
           [defaults integerForKey:name], [defaults floatForKey:name], [defaults doubleForKey:name],
           [defaults arrayForKey:name] != 0, [defaults dictionaryForKey:name] != 0);
}

static const char *const keys[] = {"sakeText", "sakeYes", "sakeNo", "sakeTrue", "sakeNumber", "sakeReal", "sakeJunk",
                                   "sakeList", "sakeMap", "sakeFlag", "sakeInteger", "sakeFloat", "sakeDouble", "sakeSet"};

int main(void) {
    void *pool = objc_autoreleasePoolPush();
    NSUserDefaults *defaults = [NSUserDefaults standardUserDefaults];
    printf("same %d\n", defaults == [NSUserDefaults standardUserDefaults]);
    for (int at = 0; at < 14; at++) {
        [defaults removeObjectForKey:text(keys[at])];
    }
    read(defaults, "sakeText");
    NSMutableDictionary *registered = [NSMutableDictionary dictionary];
    [registered setObject:text("hello") forKey:text("sakeText")];
    [registered setObject:text("YES") forKey:text("sakeYes")];
    [registered setObject:text("no") forKey:text("sakeNo")];
    [registered setObject:text("true") forKey:text("sakeTrue")];
    [registered setObject:text("42.9") forKey:text("sakeNumber")];
    [registered setObject:text(" -7abc") forKey:text("sakeReal")];
    [registered setObject:text("junk") forKey:text("sakeJunk")];
    [registered setObject:[NSArray arrayWithObjects:text("a"), text("b"), (id)0] forKey:text("sakeList")];
    [registered setObject:[NSDictionary dictionaryWithObject:text("v") forKey:text("k")] forKey:text("sakeMap")];
    [defaults registerDefaults:registered];
    for (int at = 0; at < 9; at++) {
        read(defaults, keys[at]);
    }
    [defaults setObject:text("set") forKey:text("sakeText")];
    [defaults setBool:1 forKey:text("sakeFlag")];
    [defaults setInteger:-12 forKey:text("sakeInteger")];
    [defaults setFloat:0.1f forKey:text("sakeFloat")];
    [defaults setDouble:1e21 forKey:text("sakeDouble")];
    [defaults setObject:[NSNumber numberWithDouble:2.5] forKey:text("sakeSet")];
    read(defaults, "sakeText");
    read(defaults, "sakeFlag");
    read(defaults, "sakeInteger");
    read(defaults, "sakeFloat");
    read(defaults, "sakeDouble");
    read(defaults, "sakeSet");
    [defaults registerDefaults:[NSDictionary dictionaryWithObject:text("again") forKey:text("sakeText")]];
    [defaults removeObjectForKey:text("sakeText")];
    read(defaults, "sakeText");
    [defaults registerDefaults:[NSDictionary dictionaryWithObject:text("later") forKey:text("sakeNo")]];
    read(defaults, "sakeNo");
    read(defaults, "sakeYes");
    [defaults setObject:0 forKey:text("sakeFlag")];
    read(defaults, "sakeFlag");
    static const char *const texts[] = {"1", "0", "2", "-1", "01", " 1", "1 ", "yes", "Yes", "TRUE", "True", "y", "Y",
                                        "t", "T", "n", "NO", "false", "YES ", " YES", "yesterday", "on", "42", "+5",
                                        " 42", "42 ", "42abc", "0x10", "1e3", "-0", ".5", "+.5", "1.", "nan", "inf",
                                        "Infinity", "0x1p3", "9223372036854775807", "9223372036854775808",
                                        "-9223372036854775809", "", "\t8", "\n8", "1,5", "1.0", "- 1", "--1"};
    for (int at = 0; at < 47; at++) {
        NSString *name = text("sakeText");
        [defaults setObject:text(texts[at]) forKey:name];
        printf("text %d [%s] bool %d integer %ld float %.9g double %.17g\n", at, texts[at], [defaults boolForKey:name],
               [defaults integerForKey:name], [defaults floatForKey:name], [defaults doubleForKey:name]);
    }
    printf("synchronize %d\n", [defaults synchronize]);
    for (int at = 0; at < 14; at++) {
        [defaults removeObjectForKey:text(keys[at])];
    }
    [defaults synchronize];
    objc_autoreleasePoolPop(pool);
    return 0;
}
