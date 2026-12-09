//! A line and a circle fitted to points, least squares, and how far points are off them.

use crate::P;

/// A line through `point`, along the unit vector `dir`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub point: P,
    pub dir: P,
}

impl Line {
    /// The line through `a` and `b` (along x when they are one point).
    pub fn through(a: P, b: P) -> Line {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        Line { point: a, dir: if len > 0.0 { [dx / len, dy / len] } else { [1.0, 0.0] } }
    }

    /// How far `p` is from it.
    pub fn error(&self, p: P) -> f64 {
        ((p[0] - self.point[0]) * self.dir[1] - (p[1] - self.point[1]) * self.dir[0]).abs()
    }

    pub fn max_error(&self, points: &[P]) -> f64 {
        points.iter().map(|p| self.error(*p)).fold(0.0, f64::max)
    }

    pub fn rms_error(&self, points: &[P]) -> f64 {
        (points.iter().map(|p| self.error(*p).powi(2)).sum::<f64>() / points.len().max(1) as f64).sqrt()
    }

    /// The point on it nearest `p`.
    pub fn project(&self, p: P) -> P {
        let t = (p[0] - self.point[0]) * self.dir[0] + (p[1] - self.point[1]) * self.dir[1];
        [self.point[0] + t * self.dir[0], self.point[1] + t * self.dir[1]]
    }

    /// Where it crosses `other`; None when they are (all but) parallel.
    pub fn crossing(&self, other: &Line) -> Option<P> {
        let cross = self.dir[0] * other.dir[1] - self.dir[1] * other.dir[0];
        // WHY 0.05 (about 3°): flatter than that, a hair of noise moves the crossing far
        if cross.abs() < 0.05 {
            return None;
        }
        let (dx, dy) = (other.point[0] - self.point[0], other.point[1] - self.point[1]);
        let t = (dx * other.dir[1] - dy * other.dir[0]) / cross;
        Some([self.point[0] + t * self.dir[0], self.point[1] + t * self.dir[1]])
    }
}

/// A circle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub centre: P,
    pub radius: f64,
}

impl Circle {
    /// How far `p` is from it.
    pub fn error(&self, p: P) -> f64 {
        ((p[0] - self.centre[0]).hypot(p[1] - self.centre[1]) - self.radius).abs()
    }

    pub fn max_error(&self, points: &[P]) -> f64 {
        points.iter().map(|p| self.error(*p)).fold(0.0, f64::max)
    }

    pub fn rms_error(&self, points: &[P]) -> f64 {
        (points.iter().map(|p| self.error(*p).powi(2)).sum::<f64>() / points.len().max(1) as f64).sqrt()
    }

    /// The point on it nearest `p`.
    pub fn project(&self, p: P) -> P {
        let (dx, dy) = (p[0] - self.centre[0], p[1] - self.centre[1]);
        let d = dx.hypot(dy);
        if d == 0.0 {
            return [self.centre[0] + self.radius, self.centre[1]];
        }
        [self.centre[0] + dx / d * self.radius, self.centre[1] + dy / d * self.radius]
    }

    /// The bulge of the arc of it from `a` to `b` (both about on it) that turns as `along` (the
    /// ring's points it was fitted to, in order) does.
    // WHY the turn of all the points and not one point between a and b: a and b are where the
    // pieces meet, moved off the points a little; on a short arc one may pass the point between,
    // and the arc would go the long way round a large circle
    pub fn bulge(&self, a: P, b: P, along: &[P]) -> f64 {
        let angle = |p: P| (p[1] - self.centre[1]).atan2(p[0] - self.centre[0]);
        let (pi, tau) = (std::f64::consts::PI, std::f64::consts::TAU);
        let wrap = |d: f64| (d + pi).rem_euclid(tau) - pi;
        let turned: f64 = along.windows(2).map(|w| wrap(angle(w[1]) - angle(w[0]))).sum();
        // from a to b the short way, then as many whole turns as the points made
        let short = wrap(angle(b) - angle(a));
        let sweep = short + tau * ((turned - short) / tau).round();
        (sweep / 4.0).tan()
    }
}

/// The line nearest the points (the main axis of their spread); None for fewer than two.
pub fn line(points: &[P]) -> Option<Line> {
    if points.len() < 2 {
        return None;
    }
    let m = points.len() as f64;
    let c = [points.iter().map(|p| p[0]).sum::<f64>() / m, points.iter().map(|p| p[1]).sum::<f64>() / m];
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in points {
        let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
        (sxx, syy, sxy) = (sxx + dx * dx, syy + dy * dy, sxy + dx * dy);
    }
    if sxx + syy == 0.0 {
        return None;
    }
    let angle = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    Some(Line { point: c, dir: [angle.cos(), angle.sin()] })
}

/// The circle nearest the points: first algebraically (Kåsa: least squares of x² + y² + Dx + Ey + F),
/// then by its true distances (a few Gauss–Newton steps). None for fewer than three points, or
/// points all on a line.
pub fn circle(points: &[P]) -> Option<Circle> {
    if points.len() < 3 {
        return None;
    }
    let m = points.len() as f64;
    // about their middle, for the sums not to lose digits far from the origin
    let o = [points.iter().map(|p| p[0]).sum::<f64>() / m, points.iter().map(|p| p[1]).sum::<f64>() / m];
    let mut a = [[0.0; 3]; 3];
    let mut v = [0.0; 3];
    for p in points {
        let (x, y) = (p[0] - o[0], p[1] - o[1]);
        let z = x * x + y * y;
        let row = [x, y, 1.0];
        for r in 0..3 {
            for c in 0..3 {
                a[r][c] += row[r] * row[c];
            }
            v[r] -= row[r] * z;
        }
    }
    let [d, e, f] = solve3(a, v)?;
    let (cx, cy) = (-d / 2.0, -e / 2.0);
    let r2 = cx * cx + cy * cy - f;
    if !(r2 > 0.0) || !r2.is_finite() {
        return None;
    }
    let (mut cx, mut cy, mut r) = (cx, cy, r2.sqrt());
    // WHY refined: the algebraic fit leans towards smaller circles on a short arc; the true
    // distances do not
    for _ in 0..8 {
        let mut a = [[0.0; 3]; 3];
        let mut v = [0.0; 3];
        for p in points {
            let (x, y) = (p[0] - o[0] - cx, p[1] - o[1] - cy);
            let dd = x.hypot(y);
            if dd == 0.0 {
                continue;
            }
            let row = [-x / dd, -y / dd, -1.0];
            let res = dd - r;
            for i in 0..3 {
                for j in 0..3 {
                    a[i][j] += row[i] * row[j];
                }
                v[i] -= row[i] * res;
            }
        }
        let Some([dx, dy, dr]) = solve3(a, v) else { break };
        (cx, cy, r) = (cx + dx, cy + dy, r + dr);
        if dx.abs() + dy.abs() + dr.abs() < 1e-9 {
            break;
        }
    }
    (r > 0.0 && r.is_finite()).then_some(Circle { centre: [cx + o[0], cy + o[1]], radius: r })
}

/// `a` x = `v` by elimination with pivoting; None when `a` is (all but) singular.
fn solve3(mut a: [[f64; 3]; 3], mut v: [f64; 3]) -> Option<[f64; 3]> {
    let scale = a.iter().flatten().fold(0.0_f64, |s, x| s.max(x.abs())).max(1e-300);
    for c in 0..3 {
        let p = (c..3).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < scale * 1e-12 {
            return None;
        }
        a.swap(c, p);
        v.swap(c, p);
        for r in c + 1..3 {
            let f = a[r][c] / a[c][c];
            for k in c..3 {
                a[r][k] -= f * a[c][k];
            }
            v[r] -= f * v[c];
        }
    }
    let mut x = [0.0; 3];
    for r in (0..3).rev() {
        x[r] = (v[r] - (r + 1..3).map(|k| a[r][k] * x[k]).sum::<f64>()) / a[r][r];
    }
    Some(x)
}
