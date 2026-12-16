//! Airfoil / bluff-body geometry generation.
//!
//! The returned outline is a closed polygon ordered **counter-clockwise**
//! (upper surface from trailing edge to leading edge, then lower surface back
//! to the trailing edge). Panel normals point outwards.

use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    /// NACA-style 4-digit airfoil driven by camber + thickness.
    Airfoil,
    /// Elliptical cross-section.
    Ellipse,
    /// Thin flat plate (a very thin ellipse for solver stability).
    FlatPlate,
    /// Circular cylinder (spinning-cylinder / Magnus experiments).
    Cylinder,
}

impl ShapeKind {
    pub fn from_id(id: i32) -> Self {
        match id {
            1 => Self::Ellipse,
            2 => Self::FlatPlate,
            3 => Self::Cylinder,
            _ => Self::Airfoil,
        }
    }

    pub fn id(self) -> i32 {
        match self {
            Self::Airfoil => 0,
            Self::Ellipse => 1,
            Self::FlatPlate => 2,
            Self::Cylinder => 3,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Airfoil => "Airfoil (NACA)",
            Self::Ellipse => "Ellipse",
            Self::FlatPlate => "Flat plate",
            Self::Cylinder => "Cylinder",
        }
    }
}

/// Closed body outline in chord-normalised coordinates (chord ~ 1).
#[derive(Clone, Debug, Default)]
pub struct Geometry {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

impl Geometry {
    pub fn n(&self) -> usize {
        self.x.len()
    }

    /// Even-odd point-in-polygon test.
    pub fn contains(&self, px: f64, py: f64) -> bool {
        let n = self.n();
        if n < 3 {
            return false;
        }
        let mut inside = false;
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = (self.x[i], self.y[i]);
            let (xj, yj) = (self.x[j], self.y[j]);
            if (yi > py) != (yj > py) {
                let x_cross = xi + (py - yi) * (xj - xi) / (yj - yi);
                if px < x_cross {
                    inside = !inside;
                }
            }
            j = i;
        }
        inside
    }

    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        let mut b = (
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        );
        for i in 0..self.n() {
            b.0 = b.0.min(self.x[i]);
            b.1 = b.1.max(self.x[i]);
            b.2 = b.2.min(self.y[i]);
            b.3 = b.3.max(self.y[i]);
        }
        b
    }
}

/// Generate a closed outline.
///
/// * `camber` / `thickness` are fractions of chord (0.02 = 2%).
/// * `half_panels` is the number of panels per surface; the outline has
///   `2 * half_panels` nodes.
pub fn generate(kind: ShapeKind, camber: f64, thickness: f64, half_panels: usize) -> Geometry {
    let n = half_panels.max(8);
    match kind {
        ShapeKind::Airfoil => naca(camber, thickness, n),
        ShapeKind::Ellipse => ellipse(thickness.clamp(0.02, 1.0), n),
        ShapeKind::FlatPlate => ellipse(0.012, n),
        ShapeKind::Cylinder => ellipse(1.0, n),
    }
}

/// NACA-style camber line and thickness distribution.
fn camber_line(x: f64, m: f64, p: f64) -> (f64, f64) {
    if m <= 0.0 {
        return (0.0, 0.0);
    }
    if x < p {
        let yc = m / (p * p) * (2.0 * p * x - x * x);
        let dy = 2.0 * m / (p * p) * (p - x);
        (yc, dy)
    } else {
        let q = 1.0 - p;
        let yc = m / (q * q) * ((1.0 - 2.0 * p) + 2.0 * p * x - x * x);
        let dy = 2.0 * m / (q * q) * (p - x);
        (yc, dy)
    }
}

fn thickness_dist(x: f64, t: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    5.0 * t
        * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x * x * x
            - 0.1036 * x * x * x * x)
}

fn naca(camber: f64, thickness: f64, n: usize) -> Geometry {
    let m = camber.clamp(0.0, 0.25);
    let t = thickness.clamp(0.004, 0.5);
    let p = 0.4;
    let mut x = Vec::with_capacity(2 * n);
    let mut y = Vec::with_capacity(2 * n);

    // Upper surface: trailing edge -> leading edge.
    for i in 0..=n {
        let theta = PI * i as f64 / n as f64;
        let xs = 0.5 * (1.0 + theta.cos());
        let (yc, dy) = camber_line(xs, m, p);
        let yt = thickness_dist(xs, t);
        let ang = dy.atan();
        x.push((xs - yt * ang.sin()).max(0.0));
        y.push(yc + yt * ang.cos());
    }

    // Lower surface: leading edge -> trailing edge (both endpoints already added).
    for i in 1..n {
        let theta = PI * i as f64 / n as f64;
        let xs = 0.5 * (1.0 - theta.cos());
        let (yc, dy) = camber_line(xs, m, p);
        let yt = thickness_dist(xs, t);
        let ang = dy.atan();
        x.push((xs + yt * ang.sin()).min(1.0));
        y.push(yc - yt * ang.cos());
    }

    Geometry { x, y }
}

fn ellipse(thickness: f64, n: usize) -> Geometry {
    let m = 2 * n;
    let mut x = Vec::with_capacity(m);
    let mut y = Vec::with_capacity(m);
    for i in 0..m {
        let theta = TAU * i as f64 / m as f64;
        x.push(0.5 * (1.0 + theta.cos()));
        y.push(0.5 * thickness * theta.sin());
    }
    Geometry { x, y }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_shapes() {
        for kind in [
            ShapeKind::Airfoil,
            ShapeKind::Ellipse,
            ShapeKind::FlatPlate,
            ShapeKind::Cylinder,
        ] {
            let g = generate(kind, 0.02, 0.12, 40);
            assert_eq!(g.n(), 80);
            let (x0, x1, y0, y1) = g.bounds();
            assert!(x1 - x0 > 0.9, "{kind:?} chord");
            assert!(y1 > y0, "{kind:?} thickness");
        }
    }

    #[test]
    fn airfoil_contains_inside_point() {
        let g = generate(ShapeKind::Airfoil, 0.02, 0.12, 40);
        assert!(g.contains(0.4, 0.0));
        assert!(!g.contains(0.4, 0.3));
        assert!(!g.contains(-0.2, 0.0));
    }

    #[test]
    fn camber_lifts_midline() {
        let flat = generate(ShapeKind::Airfoil, 0.0, 0.12, 40);
        let cambered = generate(ShapeKind::Airfoil, 0.06, 0.12, 40);
        let max_y_flat = flat.y.iter().cloned().fold(f64::MIN, f64::max);
        let max_y_cam = cambered.y.iter().cloned().fold(f64::MIN, f64::max);
        assert!(max_y_cam > max_y_flat + 0.03);
    }
}
