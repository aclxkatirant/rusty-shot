//! Rectangle maths. `r` and `b` are exclusive.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct R {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

pub type P = (i32, i32);

impl R {
    pub const fn new(l: i32, t: i32, r: i32, b: i32) -> R {
        R { l, t, r, b }
    }
    /// Rectangle spanned by two points, in any drag direction.
    pub fn span(a: P, b: P) -> R {
        R::new(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
    }
    pub fn w(&self) -> i32 {
        self.r - self.l
    }
    pub fn h(&self) -> i32 {
        self.b - self.t
    }
    pub fn empty(&self) -> bool {
        self.r <= self.l || self.b <= self.t
    }
    pub fn grow(&self, n: i32) -> R {
        R::new(self.l - n, self.t - n, self.r + n, self.b + n)
    }
    pub fn shift(&self, dx: i32, dy: i32) -> R {
        R::new(self.l + dx, self.t + dy, self.r + dx, self.b + dy)
    }
    pub fn union(&self, o: &R) -> R {
        if self.empty() {
            return *o;
        }
        if o.empty() {
            return *self;
        }
        R::new(self.l.min(o.l), self.t.min(o.t), self.r.max(o.r), self.b.max(o.b))
    }
    pub fn clip(&self, o: &R) -> R {
        let c = R::new(self.l.max(o.l), self.t.max(o.t), self.r.min(o.r), self.b.min(o.b));
        if c.empty() { R::default() } else { c }
    }
    pub fn has(&self, p: P) -> bool {
        p.0 >= self.l && p.0 < self.r && p.1 >= self.t && p.1 < self.b
    }
    pub fn center(&self) -> P {
        ((self.l + self.r) / 2, (self.t + self.b) / 2)
    }
    /// Moves the rectangle, without resizing it, so that it lies inside `o`.
    pub fn push_into(&self, o: &R) -> R {
        let dx = (o.r - self.r).min(0).max(o.l - self.l);
        let dy = (o.b - self.b).min(0).max(o.t - self.t);
        self.shift(dx, dy)
    }
}

/// `Shift` while drawing a line: snap to the nearest 45 degree direction.
pub fn snap_line(a: P, b: P) -> P {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (ax, ay) = (dx.abs(), dy.abs());
    if ax > ay * 2 {
        (b.0, a.1)
    } else if ay > ax * 2 {
        (a.0, b.1)
    } else {
        snap_square(a, b)
    }
}

/// `Shift` while drawing a box: equal width and height.
pub fn snap_square(a: P, b: P) -> P {
    let n = (b.0 - a.0).abs().max((b.1 - a.1).abs());
    let s = |d: i32| if d < 0 { -n } else { n };
    (a.0 + s(b.0 - a.0), a.1 + s(b.1 - a.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_ignores_drag_direction() {
        assert_eq!(R::span((10, 20), (3, 4)), R::span((3, 4), (10, 20)));
        assert_eq!(R::span((-5, 2), (5, -2)), R::new(-5, -2, 5, 2));
    }
    #[test]
    fn clip_and_union() {
        let a = R::new(0, 0, 10, 10);
        assert_eq!(a.clip(&R::new(5, 5, 20, 20)), R::new(5, 5, 10, 10));
        assert!(a.clip(&R::new(50, 50, 60, 60)).empty());
        assert_eq!(a.union(&R::default()), a);
    }
    #[test]
    fn push_into_keeps_size() {
        let o = R::new(-100, 0, 100, 100);
        assert_eq!(R::new(90, 95, 110, 105).push_into(&o), R::new(80, 90, 100, 100));
        assert_eq!(R::new(-120, -5, -100, 5).push_into(&o), R::new(-100, 0, -80, 10));
        assert_eq!(R::new(0, 0, 5, 5).push_into(&o), R::new(0, 0, 5, 5));
    }
    #[test]
    fn snapping() {
        assert_eq!(snap_line((0, 0), (100, 7)), (100, 0));
        assert_eq!(snap_line((0, 0), (3, -90)), (0, -90));
        assert_eq!(snap_line((0, 0), (50, -48)), (50, -50));
        assert_eq!(snap_square((10, 10), (0, 40)), (-20, 40));
    }
}
