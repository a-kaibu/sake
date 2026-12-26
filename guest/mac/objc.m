// 自前の Objective-C のランタイムの試験: メッセージ・継承・super・カテゴリ・参照の数・自動解放・ARC の片付け。
// SDK を使わないので、使う宣言はここに書く。出力は本物の macOS と同じになる。
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (instancetype)alloc;
+ (instancetype)new;
+ (Class)class;
- (instancetype)init;
- (Class)class;
- (instancetype)retain;
- (oneway void)release;
- (instancetype)autorelease;
- (void)dealloc;
@end

int printf(const char *, ...);

@interface Shape : NSObject {
@public
    long sides;
}
+ (const char *)family;
- (const char *)name;
- (long)area:(long)width height:(long)height;
- (void)describe;
@end

@implementation Shape
+ (const char *)family { return "shape"; }
- (instancetype)init {
    self = [super init];
    if (self) sides = 4;
    return self;
}
- (const char *)name { return "shape"; }
- (long)area:(long)width height:(long)height { return width * height; }
- (void)describe { printf("%s %ld %ld\n", [self name], sides, [self area:3 height:5]); }
- (void)dealloc {
    printf("dealloc %s\n", [self name]);
    [super dealloc];
}
@end

@interface Triangle : Shape {
@public
    double scale;
}
@end

@implementation Triangle
+ (const char *)family { return "triangle"; }
- (instancetype)init {
    self = [super init];
    if (self) {
        sides = 3;
        scale = 2.5;
    }
    return self;
}
- (const char *)name { return "triangle"; }
- (long)area:(long)width height:(long)height { return [super area:width height:height] / 2; }
@end

@interface Shape (Extra)
- (void)extra:(long)a b:(long)b c:(long)c d:(long)d e:(long)e x:(double)x y:(double)y;
@end

@implementation Shape (Extra)
- (void)extra:(long)a b:(long)b c:(long)c d:(long)d e:(long)e x:(double)x y:(double)y {
    printf("extra %ld %ld %ld %ld %ld %.2f %.2f %ld\n", a, b, c, d, e, x, y, sides);
}
@end

int main(void) {
    Shape *shape = [[Shape alloc] init];
    [shape describe];
    Triangle *triangle = [Triangle new];
    [triangle describe];
    [triangle extra:1 b:2 c:3 d:4 e:5 x:triangle->scale y:0.5];
    printf("%s %s\n", [Shape family], [[triangle class] family]);
    Shape *nobody = 0;
    printf("nil %ld\n", [nobody area:3 height:5]);
    [shape retain];
    [shape release];
    printf("still %ld\n", shape->sides);
    [shape release];
    @autoreleasepool {
        [[triangle retain] autorelease];
        @autoreleasepool {
            [[[Shape alloc] init] autorelease];
            printf("inner\n");
        }
        printf("outer\n");
    }
    [triangle release];
    printf("done\n");
    return 0;
}
