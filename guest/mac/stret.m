// Messages that return structures: one too large for registers (objc_msgSend_stret), one that fits in
// them, to an object, from a subclass to its superclass, and to nil. Declares what it uses; needs no
// SDK header.
__attribute__((objc_root_class))
@interface NSObject {
    Class isa;
}
+ (id)alloc;
@end

extern void objc_msgSend_stret(void);
int printf(const char *, ...);

typedef struct {
    double x, y, width, height;
} Rect;
typedef struct {
    long a, b, c;
} Triple;
typedef struct {
    double x, y;
} Point;

@interface Shape : NSObject
- (Rect)frame;
- (Rect)offset:(double)by and:(long)more;
- (Triple)triple:(long)first;
- (Point)point;
@end
@implementation Shape
- (Rect)frame {
    return (Rect){1, 2, 3, 4};
}
- (Rect)offset:(double)by and:(long)more {
    Rect r = [self frame];
    r.x += by;
    r.y += (double)more;
    return r;
}
- (Triple)triple:(long)first {
    return (Triple){first, first + 1, first + 2};
}
- (Point)point {
    return (Point){5, 6};
}
@end

@interface Wider : Shape
@end
@implementation Wider
- (Rect)frame {
    Rect r = [super frame];
    r.width += 10;
    return r;
}
- (Triple)triple:(long)first {
    return [super triple:first * 2];
}
@end

static void rect(const char *name, Rect r) {
    printf("%s %g %g %g %g\n", name, r.x, r.y, r.width, r.height);
}

int main(void) {
    Shape *shape = [Shape alloc];
    Wider *wider = [Wider alloc];
    rect("frame", [shape frame]);
    rect("offset", [shape offset:0.5 and:7]);
    rect("wider", [wider frame]);
    rect("wider offset", [wider offset:1 and:2]);
    Triple t = [wider triple:4];
    printf("triple %ld %ld %ld\n", t.a, t.b, t.c);
    Point p = [wider point];
    printf("point %g %g\n", p.x, p.y);
    // (called as the function it is, a message to nil shows what objc_msgSend_stret itself does to the
    // memory it was given and returns, which the compiler hides behind its own test for nil)
    void *(*send)(Rect *, id, SEL) = (void *(*)(Rect *, id, SEL))objc_msgSend_stret;
    Rect kept = {9, 8, 7, 6};
    void *answer = send(&kept, 0, @selector(frame));
    rect("nil", kept);
    printf("nil returns the memory %d\n", answer == &kept);
    return 0;
}
