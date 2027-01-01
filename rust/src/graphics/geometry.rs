use macroquad::prelude::*;
use std::f32::consts::PI;

const FLATNESS: f32 = 0.5;

/// 4-point Gauss-Legendre quadrature nodes and weights on [-1, 1].
const GL4_NODES: [f32; 4] = [-0.861_136_3, -0.339_981_05, 0.339_981_05, 0.861_136_3];
const GL4_WEIGHTS: [f32; 4] = [0.347_854_85, 0.652_145_15, 0.652_145_15, 0.347_854_85];

const SMALL_SIGMA: f64 = 1e-3;
const MAX_ETA: f32 = 4.0;

#[derive(Debug, Clone, Copy)]
pub struct AreaGrad {
    pub dp0: Vec2,
    pub dp1: Vec2,
    pub du: f32,
    pub dv: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct LengthGrad {
    pub length: f32,
    pub dp0: Vec2,
    pub dp1: Vec2,
    pub du: f32,
    pub dv: f32,
}

/// A symmetric elliptic arc connecting `p0` to `p1`, parameterized by two
/// unbounded, symmetric half-edge coordinates `u` and `v`:
/// - circular sagitta ratio `sigma = u - v = tan(theta / 2)`
/// - log-aspect-ratio `eta = u + v` (`eta = 0` is an exact circular arc)
#[derive(Debug, Clone, Copy)]
pub struct EllipticArc {
    pub p0: Vec2,
    pub p1: Vec2,
    pub u: f32,
    pub v: f32,
}

impl EllipticArc {
    pub fn new(p0: Vec2, p1: Vec2, u: f32, v: f32) -> Self {
        Self { p0, p1, u, v }
    }

    #[inline]
    pub fn sigma(&self) -> f32 {
        self.u - self.v
    }

    #[inline]
    pub fn eta(&self) -> f32 {
        (self.u + self.v).clamp(-MAX_ETA, MAX_ETA)
    }

    #[inline]
    pub fn midpoint(&self) -> Vec2 {
        0.5 * (self.p0 + self.p1)
    }

    #[inline]
    pub fn half_chord(&self) -> Vec2 {
        0.5 * (self.p1 - self.p0)
    }

    #[inline]
    fn alpha(s: f32, sigma: f32) -> f32 {
        let s = s as f64;
        let sig = sigma as f64;
        let val = if sig.abs() < SMALL_SIGMA {
            s + (2.0 / 3.0) * s * (1.0 - s * s) * sig * sig
        } else {
            let theta = 2.0 * sig.atan();
            (1.0 + sig * sig) * (s * theta).sin() / (2.0 * sig)
        };
        val as f32
    }

    #[inline]
    fn beta(s: f32, sigma: f32) -> f32 {
        let s = s as f64;
        let sig = sigma as f64;
        let val = if sig.abs() < SMALL_SIGMA {
            let s2 = s * s;
            let one_minus_s2 = 1.0 - s2;
            one_minus_s2 * sig - one_minus_s2 * (1.0 + s2) * sig * sig * sig / 3.0
        } else {
            let theta = 2.0 * sig.atan();
            let sig2 = sig * sig;
            ((1.0 + sig2) * (s * theta).cos() - (1.0 - sig2)) / (2.0 * sig)
        };
        val as f32
    }

    #[inline]
    fn alpha_sigma(s: f32, sigma: f32) -> f32 {
        let s = s as f64;
        let sig = sigma as f64;
        let val = if sig.abs() < SMALL_SIGMA {
            (4.0 / 3.0) * s * (1.0 - s * s) * sig
        } else {
            let theta = 2.0 * sig.atan();
            let st = s * theta;
            let sig2 = sig * sig;
            (2.0 * sig * s * st.cos() - (1.0 - sig2) * st.sin()) / (2.0 * sig2)
        };
        val as f32
    }

    #[inline]
    fn beta_sigma(s: f32, sigma: f32) -> f32 {
        let s = s as f64;
        let sig = sigma as f64;
        let val = if sig.abs() < SMALL_SIGMA {
            let s2 = s * s;
            let one_minus_s2 = 1.0 - s2;
            one_minus_s2 - one_minus_s2 * (1.0 + s2) * sig * sig
        } else {
            let theta = 2.0 * sig.atan();
            let st = s * theta;
            let sig2 = sig * sig;
            ((1.0 + sig2) - 2.0 * sig * s * st.sin() - (1.0 - sig2) * st.cos()) / (2.0 * sig2)
        };
        val as f32
    }

    #[inline]
    fn g(sigma: f32) -> f32 {
        let sig = sigma as f64;
        let val = if sig.abs() < SMALL_SIGMA {
            (4.0 / 3.0) * sig + (4.0 / 15.0) * sig * sig * sig
        } else {
            let sig2 = sig * sig;
            let one_plus = 1.0 + sig2;
            (one_plus * one_plus * sig.atan() - sig * (1.0 - sig2)) / (2.0 * sig2)
        };
        val as f32
    }

    #[inline]
    fn g_prime(sigma: f32) -> f32 {
        let sig = sigma as f64;
        let val = if sig.abs() < SMALL_SIGMA {
            (4.0 / 3.0) + (4.0 / 5.0) * sig * sig
        } else {
            let sig2 = sig * sig;
            (1.0 + sig2) * (sig - (1.0 - sig2) * sig.atan()) / (sig2 * sig)
        };
        val as f32
    }

    /// Evaluates a point on the arc for `s` in `[-1, 1]`.
    pub fn eval(&self, s: f32) -> Vec2 {
        let sigma = self.sigma();
        let e_eta = self.eta().exp();
        let m = self.midpoint();
        let a = self.half_chord();
        let a_perp = a.perp();
        m + Self::alpha(s, sigma) * a + e_eta * Self::beta(s, sigma) * a_perp
    }

    /// Evaluates the midpoint apex `E(0) = m + e^eta * sigma * a_perp`.
    pub fn apex(&self) -> Vec2 {
        let a = self.half_chord();
        self.midpoint() + self.eta().exp() * self.sigma() * a.perp()
    }

    /// Tangent vector `dE/ds` at the start vertex `p0` (`s = -1`).
    pub fn tangent_at_start(&self) -> Vec2 {
        let sigma = self.sigma();
        let sig = sigma as f64;
        let sig2 = sig * sig;
        let psi = if sig.abs() < SMALL_SIGMA {
            1.0 + (2.0 / 3.0) * sig2
        } else {
            (1.0 + sig2) * sig.atan() / sig
        } as f32;
        let e_eta = self.eta().exp();
        let a = self.half_chord();
        let a_perp = a.perp();
        let cos_th = ((1.0 - sig2) / (1.0 + sig2)) as f32;
        let sin_th = ((2.0 * sig) / (1.0 + sig2)) as f32;
        psi * (cos_th * a + e_eta * sin_th * a_perp)
    }

    /// Signed area contribution of this directed edge to the clockwise face on its right.
    pub fn area(&self) -> f32 {
        let a = self.half_chord();
        let d2 = a.length_squared();
        let chord_tri = 0.5 * (self.p1.x * self.p0.y - self.p0.x * self.p1.y);
        chord_tri + d2 * self.eta().exp() * Self::g(self.sigma())
    }

    /// Closed-form gradient of `area()` with respect to `(p0, p1, u, v)`.
    pub fn area_grad(&self) -> AreaGrad {
        let sigma = self.sigma();
        let e_eta = self.eta().exp();
        let a = self.half_chord();
        let d2 = a.length_squared();
        let g = Self::g(sigma);
        let gp = Self::g_prime(sigma);

        let dp0 = 0.5 * self.p1.perp() - e_eta * g * a;
        let dp1 = -0.5 * self.p0.perp() + e_eta * g * a;
        let du = d2 * e_eta * (g + gp);
        let dv = d2 * e_eta * (g - gp);
        AreaGrad { dp0, dp1, du, dv }
    }

    /// Evaluates arc length and its gradient with respect to `(p0, p1, u, v)`
    /// via 4-point Gauss-Legendre quadrature on `[0, 1]`.
    pub fn length_and_grad(&self) -> LengthGrad {
        let sig = self.sigma() as f64;
        let eta = self.eta() as f64;
        let theta = 2.0 * sig.atan();
        let e2 = (2.0 * eta).exp();
        let sig2 = sig * sig;

        let (psi, psi_p, two_atan_over_sig) = if sig.abs() < SMALL_SIGMA {
            (
                1.0 + (2.0 / 3.0) * sig2,
                (4.0 / 3.0) * sig - (8.0 / 15.0) * sig * sig2,
                2.0 - (2.0 / 3.0) * sig2,
            )
        } else {
            let at = sig.atan();
            (
                (1.0 + sig2) * at / sig,
                (sig - (1.0 - sig2) * at) / sig2,
                2.0 * at / sig,
            )
        };

        let mut int_w = 0.0_f64;
        let mut int_eta = 0.0_f64;
        let mut int_sig = 0.0_f64;
        for i in 0..4 {
            let s = 0.5 * (GL4_NODES[i] as f64 + 1.0);
            let w = 0.5 * (GL4_WEIGHTS[i] as f64);
            let (sn, cs) = (s * theta).sin_cos();
            let big_w = (cs * cs + e2 * sn * sn).sqrt();
            int_w += w * big_w;
            int_eta += w * (e2 * sn * sn) / big_w;
            int_sig += w * ((e2 - 1.0) * s * sn * cs) / big_w;
        }

        let phi = (psi * int_w) as f32;
        let dphi_deta = (psi * int_eta) as f32;
        let dphi_dsig = (psi_p * int_w + two_atan_over_sig * int_sig) as f32;

        let a = self.half_chord();
        let d = a.length();
        let a_hat = if d > 1e-8 { a / d } else { Vec2::ZERO };

        LengthGrad {
            length: 2.0 * d * phi,
            dp0: -phi * a_hat,
            dp1: phi * a_hat,
            du: 2.0 * d * (dphi_deta + dphi_dsig),
            dv: 2.0 * d * (dphi_deta - dphi_dsig),
        }
    }

    /// Evaluates the 2x6 Jacobian `dE/dq_e` at `s` in `[-1, 1]`, with columns
    /// ordered `[u, v, p0.x, p0.y, p1.x, p1.y]`.
    pub fn jacobian(&self, s: f32) -> [[f32; 6]; 2] {
        let sigma = self.sigma();
        let e_eta = self.eta().exp();
        let a = self.half_chord();
        let a_perp = a.perp();

        let al = Self::alpha(s, sigma);
        let be = Self::beta(s, sigma);
        let al_s = Self::alpha_sigma(s, sigma);
        let be_s = Self::beta_sigma(s, sigma);

        let de_dsig = al_s * a + e_eta * be_s * a_perp;
        let de_deta = e_eta * be * a_perp;
        let de_du = de_deta + de_dsig;
        let de_dv = de_deta - de_dsig;

        let c0 = 0.5 * (1.0 - al);
        let c1 = 0.5 * (1.0 + al);
        let r = 0.5 * e_eta * be;

        [
            [de_du.x, de_dv.x, c0, r, c1, -r],
            [de_du.y, de_dv.y, -r, c0, r, c1],
        ]
    }

    /// Evaluates the 6x6 symmetric local mass matrix `(1/2) * integral_{-1}^1 J^T J ds`
    /// (unit wall mass `m = 1`) via 4-point Gauss-Legendre quadrature, exploiting
    /// `±s` symmetry to evaluate trig functions at only 2 positive nodes.
    pub fn local_mass_matrix(&self) -> [[f32; 6]; 6] {
        let sigma = self.sigma();
        let sig = sigma as f64;
        let e_eta = self.eta().exp();
        let a = self.half_chord();
        let a_perp = a.perp();

        let small = sig.abs() < SMALL_SIGMA;
        let sig2 = sig * sig;
        let theta = if small { 0.0 } else { 2.0 * sig.atan() };
        let one_plus = 1.0 + sig2;
        let one_minus = 1.0 - sig2;
        let inv_2sig = if small { 0.0 } else { 0.5 / sig };
        let inv_2sig2 = if small { 0.0 } else { 0.5 / sig2 };

        let mut m = [[0.0_f32; 6]; 6];

        // GL4_NODES[2] and GL4_NODES[3] are the two positive nodes (+s0, +s1);
        // their negatives (-s0, -s1) share identical weights and satisfy:
        //   alpha(-s) = -alpha(s),       beta(-s) = +beta(s)
        //   alpha_sig(-s) = -alpha_sig(s), beta_sig(-s) = +beta_sig(s)
        for q in 2..4 {
            let s = GL4_NODES[q] as f64;
            let w = 0.5 * GL4_WEIGHTS[q];

            let (al, be, al_s, be_s) = if small {
                let s2 = s * s;
                let om = 1.0 - s2;
                (
                    (s + (2.0 / 3.0) * s * om * sig2) as f32,
                    (om * sig - om * (1.0 + s2) * sig * sig2 / 3.0) as f32,
                    ((4.0 / 3.0) * s * om * sig) as f32,
                    (om - om * (1.0 + s2) * sig2) as f32,
                )
            } else {
                let (sn, cs) = (s * theta).sin_cos();
                (
                    (one_plus * sn * inv_2sig) as f32,
                    ((one_plus * cs - one_minus) * inv_2sig) as f32,
                    ((2.0 * sig * s * cs - one_minus * sn) * inv_2sig2) as f32,
                    ((one_plus - 2.0 * sig * s * sn - one_minus * cs) * inv_2sig2) as f32,
                )
            };

            let de_deta = e_eta * be * a_perp;
            let r = 0.5 * e_eta * be;
            let c0_pos = 0.5 * (1.0 - al);
            let c1_pos = 0.5 * (1.0 + al);

            // +s node
            let de_dsig_pos = al_s * a + e_eta * be_s * a_perp;
            let du_pos = de_deta + de_dsig_pos;
            let dv_pos = de_deta - de_dsig_pos;
            let jp = [
                [du_pos.x, dv_pos.x, c0_pos, r, c1_pos, -r],
                [du_pos.y, dv_pos.y, -r, c0_pos, r, c1_pos],
            ];

            // -s node (alpha -> -al, alpha_sig -> -al_s, beta & beta_sig unchanged)
            let de_dsig_neg = -al_s * a + e_eta * be_s * a_perp;
            let du_neg = de_deta + de_dsig_neg;
            let dv_neg = de_deta - de_dsig_neg;
            let jn = [
                [du_neg.x, dv_neg.x, c1_pos, r, c0_pos, -r],
                [du_neg.y, dv_neg.y, -r, c1_pos, r, c0_pos],
            ];

            for row in 0..6 {
                let p0 = jp[0][row];
                let p1 = jp[1][row];
                let n0 = jn[0][row];
                let n1 = jn[1][row];
                for col in row..6 {
                    m[row][col] +=
                        w * (p0 * jp[0][col] + p1 * jp[1][col] + n0 * jn[0][col] + n1 * jn[1][col]);
                }
            }
        }
        for row in 0..6 {
            for col in 0..row {
                m[row][col] = m[col][row];
            }
        }
        m
    }

    /// Flattens the elliptic arc into a polyline (start-inclusive, end-exclusive)
    /// using incremental angle rotation (zero trig inside the loop).
    pub fn flatten(&self, points: &mut Vec<Vec2>) {
        let sigma = self.sigma();
        let abs_sig = sigma.abs();
        if abs_sig < 1e-3 {
            points.push(self.p0);
            return;
        }

        let a = self.half_chord();
        let d = a.length();
        let sig = sigma as f64;
        let abs_sig64 = abs_sig as f64;
        let at_abs = abs_sig64.atan();
        let theta_abs = 2.0 * at_abs;
        let sig2 = sig * sig;
        let psi = (1.0 + sig2) * at_abs / abs_sig64;
        let e_eta = self.eta().exp();
        let stretch = e_eta.max(1.0) as f64;
        let est = ((d as f64 * stretch * theta_abs * psi) / (2.0 * FLATNESS as f64))
            .sqrt()
            .ceil() as usize;
        let segments = est.clamp(2, 48);

        let theta = 2.0 * sig.atan();
        let dth = 2.0 * theta / (segments as f64);
        let (sin_dth, cos_dth) = dth.sin_cos();

        // Start at s = -1 => angle = -theta, where sin(-theta) = -2*sig/(1+sig^2), cos(-theta) = (1-sig^2)/(1+sig^2)
        let inv_one_plus = 1.0 / (1.0 + sig2);
        let mut sn = -2.0 * sig * inv_one_plus;
        let mut cs = (1.0 - sig2) * inv_one_plus;

        let m = self.midpoint();
        let a_perp = a.perp();
        let scale_a = ((1.0 + sig2) / (2.0 * sig)) as f32 * a;
        let scale_b = (e_eta as f64 * (1.0 + sig2) / (2.0 * sig)) as f32 * a_perp;
        let offset_b = m - (e_eta as f64 * (1.0 - sig2) / (2.0 * sig)) as f32 * a_perp;

        points.reserve(segments);
        points.push(self.p0);
        for _ in 1..segments {
            let next_sn = sn * cos_dth + cs * sin_dth;
            let next_cs = cs * cos_dth - sn * sin_dth;
            sn = next_sn;
            cs = next_cs;
            points.push(offset_b + (sn as f32) * scale_a + (cs as f32) * scale_b);
        }
    }

    /// Computes the area-weighted centroid contribution from this edge's flattened points
    /// (start-inclusive, end-exclusive) closed to `self.p1`, matching clockwise area sign.
    pub fn centroid_contrib_from_points(&self, points: &[Vec2]) -> Vec2 {
        let mut acc = Vec2::ZERO;
        let n = points.len();
        for i in 0..n {
            let a = points[i];
            let b = if i + 1 < n { points[i + 1] } else { self.p1 };
            let cross = b.x * a.y - a.x * b.y;
            acc += (a + b) * cross;
        }
        acc / 6.0
    }
}

pub fn tween_points(a: &[Vec2], b: &[Vec2], progress: f32) -> Vec<Vec2> {
    if a.len() == b.len() {
        return a
            .iter()
            .zip(b)
            .map(|(&p1, &p2)| p1.lerp(p2, progress))
            .collect();
    }

    let (big, small, morph) = if a.len() > b.len() {
        (a, b, progress)
    } else {
        (b, a, 1.0 - progress)
    };

    let ratio = (small.len() - 1) as f32 / (big.len() - 1) as f32;
    big.iter()
        .enumerate()
        .map(|(i, &p1)| {
            let f = i as f32 * ratio;
            let i_low = f.floor() as usize;
            let i_high = (i_low + 1).min(small.len() - 1);
            let p2 = small[i_low].lerp(small[i_high], f.fract());
            p1.lerp(p2, morph)
        })
        .collect()
}

struct MiterPoint {
    p1: Vec3,
    p2: Vec3,
    center: Vec3,
}

fn calculate_miter(points: &[Vec2], i: usize, width: f32, closed: bool) -> MiterPoint {
    let p = points[i];

    let prev = if i == 0 {
        if closed {
            points[points.len() - 1]
        } else {
            p - (points[1] - p)
        }
    } else {
        points[i - 1]
    };
    let next = if i == points.len() - 1 {
        if closed {
            points[0]
        } else {
            p + (p - points[i - 1])
        }
    } else {
        points[i + 1]
    };

    let mut t1 = (p - prev).normalize_or_zero();
    let mut t2 = (next - p).normalize_or_zero();

    // Fallback for coincident points
    if t1.length_squared() == 0.0 {
        t1 = t2;
    }
    if t2.length_squared() == 0.0 {
        t2 = t1;
    }
    if t1.length_squared() == 0.0 {
        t1 = Vec2::X;
        t2 = Vec2::X;
    }

    let n1 = t1.perp();
    let n2 = t2.perp();

    let mut miter_normal = (n1 + n2).normalize_or_zero();
    let mut dot = miter_normal.dot(n1);

    // Fallback if normals are exactly opposite
    if dot < 0.1 {
        miter_normal = n1;
        dot = 1.0;
    }

    // Limit the miter length to avoid huge spikes at very sharp angles
    let length = (width * 0.5 / dot).min(width * 4.0);

    let p1 = p + miter_normal * length;
    let p2 = p - miter_normal * length;

    MiterPoint {
        p1: vec3(p1.x, p1.y, 0.0),
        p2: vec3(p2.x, p2.y, 0.0),
        center: vec3(p.x, p.y, 0.0),
    }
}

/// Generates a ribbon mesh (thick line) from a sequence of points.
pub fn generate_ribbon_mesh(points: &[Vec2], width: f32, color: Color, closed: bool) -> Mesh {
    let mut vertices = Vec::with_capacity(points.len() * 2);
    let mut indices = Vec::with_capacity(points.len() * 6);

    for i in 0..points.len() {
        let miter = calculate_miter(points, i, width, closed);

        vertices.push(Vertex::new2(miter.p1, Vec2::ZERO, color));
        vertices.push(Vertex::new2(miter.p2, Vec2::ZERO, color));

        if i < points.len() - 1 {
            let base = (i * 2) as u16;
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }
    }

    if closed && points.len() > 1 {
        let base = ((points.len() - 1) * 2) as u16;
        indices.extend_from_slice(&[base, base + 1, 0, 0, base + 1, 1]);
    }

    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// Generates a glow mesh for an open edge with rounded caps.
pub fn generate_edge_glow_mesh(points: &[Vec2], width: f32, color: Color) -> Mesh {
    let mut vertices = Vec::with_capacity(points.len() * 3);
    let mut indices = Vec::with_capacity(points.len() * 12);

    let inner_color = color;
    let outer_color = Color::new(color.r, color.g, color.b, 0.0);

    for i in 0..points.len() {
        let miter = calculate_miter(points, i, width, false);

        vertices.push(Vertex::new2(miter.p1, Vec2::ZERO, outer_color));
        vertices.push(Vertex::new2(miter.center, Vec2::ZERO, inner_color));
        vertices.push(Vertex::new2(miter.p2, Vec2::ZERO, outer_color));

        if i < points.len() - 1 {
            let base = (i * 3) as u16;
            // First strip (outer1 to inner)
            indices.extend_from_slice(&[base, base + 1, base + 3, base + 3, base + 1, base + 4]);
            // Second strip (inner to outer2)
            indices.extend_from_slice(&[
                base + 1,
                base + 2,
                base + 4,
                base + 4,
                base + 2,
                base + 5,
            ]);
        }
    }

    if points.len() > 1 {
        let cap_segments = 10;

        // Start Cap
        let p_start = points[0];
        let t_start = (points[1] - points[0]).normalize_or_zero();
        let n_start = t_start.perp();

        let center_idx = 1_u16;
        let mut prev_idx = 0_u16; // outer1 at i=0

        for s in 1..cap_segments {
            let rotation = (s as f32 / cap_segments as f32) * PI;
            let pos = p_start + Vec2::from_angle(rotation).rotate(n_start) * (width * 0.5);
            let new_idx = vertices.len() as u16;
            vertices.push(Vertex::new2(
                vec3(pos.x, pos.y, 0.0),
                Vec2::ZERO,
                outer_color,
            ));

            indices.extend_from_slice(&[center_idx, prev_idx, new_idx]);
            prev_idx = new_idx;
        }
        let outer2_idx = 2_u16;
        indices.extend_from_slice(&[center_idx, prev_idx, outer2_idx]);

        // End Cap
        let last_i = points.len() - 1;
        let p_end = points[last_i];
        let t_end = (p_end - points[last_i - 1]).normalize_or_zero();
        let n_end = t_end.perp();

        let base = (last_i * 3) as u16;
        let center_idx = base + 1;
        let mut prev_idx = base; // outer1

        for s in 1..cap_segments {
            let rotation = -(s as f32 / cap_segments as f32) * PI;
            let pos = p_end + Vec2::from_angle(rotation).rotate(n_end) * (width * 0.5);
            let new_idx = vertices.len() as u16;
            vertices.push(Vertex::new2(
                vec3(pos.x, pos.y, 0.0),
                Vec2::ZERO,
                outer_color,
            ));

            indices.extend_from_slice(&[center_idx, new_idx, prev_idx]);
            prev_idx = new_idx;
        }
        let outer2_idx = base + 2;
        indices.extend_from_slice(&[center_idx, outer2_idx, prev_idx]);
    }

    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

/// Generates a glow mesh for a closed bubble using radial extrusion from a centroid.
/// Optimized triangulation algorithm for bubble mesh generation.
pub fn generate_bubble_glow_mesh(
    points: &[Vec2],
    centroid: Vec2,
    width: f32,
    color: Color,
) -> Mesh {
    let mut vertices = Vec::with_capacity(points.len() * 2);
    let mut indices = Vec::with_capacity(points.len() * 6);

    let inner_color = color;
    let outer_color = Color::new(color.r, color.g, color.b, 0.0);

    for (i, &p) in points.iter().enumerate() {
        let dir = (p - centroid).normalize_or_zero();
        let p_outer = p + dir * width;

        let base = (i * 2) as u16;
        vertices.push(Vertex::new2(vec3(p.x, p.y, 0.0), Vec2::ZERO, inner_color));
        vertices.push(Vertex::new2(
            vec3(p_outer.x, p_outer.y, 0.0),
            Vec2::ZERO,
            outer_color,
        ));

        if i < points.len() - 1 {
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }
    }

    // Close the loop
    if points.len() > 1 {
        let base = ((points.len() - 1) * 2) as u16;
        indices.extend_from_slice(&[base, base + 1, 0, 0, base + 1, 1]);
    }

    Mesh {
        vertices,
        indices,
        texture: None,
    }
}

pub fn triangulate(points: &[Vec2]) -> Vec<(Vec2, Vec2, Vec2)> {
    let mut clean_points: Vec<Vec2> = Vec::with_capacity(points.len());
    for &p in points {
        if clean_points.is_empty() || clean_points.last().unwrap().distance_squared(p) > 0.01 {
            clean_points.push(p);
        }
    }
    if clean_points.len() > 1
        && clean_points[0].distance_squared(*clean_points.last().unwrap()) <= 0.01
    {
        clean_points.pop();
    }

    if clean_points.len() < 3 {
        return vec![];
    }

    let mut indices: Vec<usize> = (0..clean_points.len()).collect();
    let mut triangles = Vec::with_capacity(clean_points.len() - 2);

    // Ensure the polygon is counter-clockwise (CCW)
    let mut area = 0.0;
    for i in 0..clean_points.len() {
        let p1 = clean_points[i];
        let p2 = clean_points[(i + 1) % clean_points.len()];
        area += p1.perp_dot(p2);
    }

    if area < 0.0 {
        indices.reverse();
    }

    let mut i = 0;
    let mut attempts = 0;

    // Standard Ear Clipping algorithm
    while indices.len() > 3 && attempts < indices.len() * 2 {
        let n = indices.len();
        let prev_idx = indices[(i + n - 1) % n];
        let curr_idx = indices[i];
        let next_idx = indices[(i + 1) % n];

        let p_prev = clean_points[prev_idx];
        let p_curr = clean_points[curr_idx];
        let p_next = clean_points[next_idx];

        let v1 = p_curr - p_prev;
        let v2 = p_next - p_curr;
        // Cross product logic for CCW polygons
        let cross = v1.perp_dot(v2);

        if cross > 0.0 {
            let is_ear = !indices.iter().any(|&test_idx| {
                test_idx != prev_idx
                    && test_idx != curr_idx
                    && test_idx != next_idx
                    && point_in_triangle(clean_points[test_idx], p_prev, p_curr, p_next)
            });

            if is_ear {
                triangles.push((p_prev, p_curr, p_next));
                indices.remove(i);
                attempts = 0;
                if i >= indices.len() {
                    i = 0;
                }
                continue;
            }
        }

        i = (i + 1) % indices.len();
        attempts += 1;
    }

    if indices.len() == 3 {
        triangles.push((
            clean_points[indices[0]],
            clean_points[indices[1]],
            clean_points[indices[2]],
        ));
    } else {
        // Fallback for self-intersecting or highly degenerate edge cases
        let base = clean_points[indices[0]];
        for j in 1..indices.len() - 1 {
            triangles.push((base, clean_points[indices[j]], clean_points[indices[j + 1]]));
        }
    }

    triangles
}

fn point_in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let d1 = (p - b).perp_dot(a - b);
    let d2 = (p - c).perp_dot(b - c);
    let d3 = (p - a).perp_dot(c - a);

    let has_neg = (d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0);
    let has_pos = (d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0);

    !(has_neg && has_pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_elliptic_arc_endpoints_and_reversal() {
        let p0 = vec2(-20.0, 15.0);
        let p1 = vec2(45.0, -10.0);
        for &(u, v) in &[(0.0, 0.0), (0.5, -0.5), (1.1, -0.8), (-0.4, 0.7)] {
            let fwd = EllipticArc::new(p0, p1, u, v);
            let rev = EllipticArc::new(p1, p0, v, u);
            assert!((fwd.eval(-1.0) - p0).length() < 1e-4);
            assert!((fwd.eval(1.0) - p1).length() < 1e-4);
            assert!((fwd.eval(0.0) - fwd.apex()).length() < 1e-4);
            assert!((fwd.eval(0.35) - rev.eval(-0.35)).length() < 1e-4);
            assert!((fwd.area() + rev.area()).abs() < 1e-2);
            assert!((fwd.length_and_grad().length - rev.length_and_grad().length).abs() < 1e-3);
        }
    }

    #[test]
    fn test_elliptic_arc_gradients_against_fd() {
        let p0 = vec2(-12.0, 7.0);
        let p1 = vec2(23.0, -9.0);
        let eps = 1e-3_f32;

        for &(u, v) in &[
            (0.0, 0.0),
            (0.5, -0.5),
            (1.2, -0.7),
            (-0.3, 0.6),
            (5.0, -4.8),
        ] {
            let arc = EllipticArc::new(p0, p1, u, v);
            let ag = arc.area_grad();
            let lg = arc.length_and_grad();
            let j = arc.jacobian(0.37);

            let ag_arr = [ag.du, ag.dv, ag.dp0.x, ag.dp0.y, ag.dp1.x, ag.dp1.y];
            let lg_arr = [lg.du, lg.dv, lg.dp0.x, lg.dp0.y, lg.dp1.x, lg.dp1.y];
            let base = [u, v, p0.x, p0.y, p1.x, p1.y];

            for idx in 0..6 {
                let step = if idx < 2 { eps } else { 1e-2_f32 };
                let mut qp = base;
                let mut qm = base;
                qp[idx] += step;
                qm[idx] -= step;
                let ap = EllipticArc::new(vec2(qp[2], qp[3]), vec2(qp[4], qp[5]), qp[0], qp[1]);
                let am = EllipticArc::new(vec2(qm[2], qm[3]), vec2(qm[4], qm[5]), qm[0], qm[1]);

                let da_fd = (ap.area() - am.area()) / (2.0 * step);
                assert!(
                    (ag_arr[idx] - da_fd).abs() <= 1e-2 * ag_arr[idx].abs().max(1.0),
                    "area_grad[{idx}] mismatch at ({u},{v}): an={} fd={da_fd}",
                    ag_arr[idx]
                );

                let dl_fd =
                    (ap.length_and_grad().length - am.length_and_grad().length) / (2.0 * step);
                assert!(
                    (lg_arr[idx] - dl_fd).abs() <= 1e-2 * lg_arr[idx].abs().max(1.0),
                    "length_grad[{idx}] mismatch at ({u},{v}): an={} fd={dl_fd}",
                    lg_arr[idx]
                );

                let de_fd = (ap.eval(0.37) - am.eval(0.37)) / (2.0 * step);
                assert!(
                    (j[0][idx] - de_fd.x).abs() <= 1e-2 * j[0][idx].abs().max(1.0)
                        && (j[1][idx] - de_fd.y).abs() <= 1e-2 * j[1][idx].abs().max(1.0),
                    "jacobian[{idx}] mismatch at ({u},{v})"
                );
            }
        }
    }

    #[test]
    fn test_elliptic_arc_young_laplace_tangent_identity() {
        let p0 = vec2(-15.0, 5.0);
        let p1 = vec2(25.0, -11.0);
        let sigma = 0.85_f32;
        let arc = EllipticArc::new(p0, p1, 0.5 * sigma, -0.5 * sigma);
        let theta = 2.0 * sigma.atan();
        let d = arc.half_chord().length();
        let tau = 0.3_f32;
        let dp = tau * theta.sin() / d;

        let lg = arc.length_and_grad();
        let f_s = -tau * lg.dp0;
        let a = arc.half_chord();
        // Relative to p0, chord triangle contributes a.perp()
        let f_p = dp * (a.perp() - EllipticArc::g(sigma) * a);
        let f_tot = f_s + f_p;
        let t_hat = arc.tangent_at_start().normalize();

        assert!(
            (f_tot - tau * t_hat).length() < 1e-4,
            "Expected tangent force {}, got {}",
            tau * t_hat,
            f_tot
        );
    }

    #[test]
    fn test_elliptic_arc_circle_area_and_centroid() {
        // Two semicircles forming a circle of radius 30 centered at (10, -20)
        let center = vec2(10.0, -20.0);
        let r = 30.0;
        let p0 = center + vec2(-r, 0.0);
        let p1 = center + vec2(r, 0.0);
        let top = EllipticArc::new(p0, p1, 0.5, -0.5);
        let bot = EllipticArc::new(p1, p0, 0.5, -0.5);

        let area = top.area() + bot.area();
        let expected_area = PI * r * r;
        assert!((area - expected_area).abs() < 1e-2);

        let mut pts_top = Vec::new();
        let mut pts_bot = Vec::new();
        top.flatten(&mut pts_top);
        bot.flatten(&mut pts_bot);
        let centroid = (top.centroid_contrib_from_points(&pts_top)
            + bot.centroid_contrib_from_points(&pts_bot))
            / area;
        assert!((centroid - center).length() < 0.5);
    }

    #[test]
    fn test_elliptic_arc_optimized_mass_and_flatten_match_direct() {
        let p0 = vec2(-18.0, 11.0);
        let p1 = vec2(27.0, -14.0);
        for &(u, v) in &[(0.0, 0.0), (0.6, -0.4), (1.3, -0.9), (-0.5, 0.8)] {
            let arc = EllipticArc::new(p0, p1, u, v);

            // Compare symmetry-optimized local_mass_matrix against direct 4-pt jacobian sum
            let m_opt = arc.local_mass_matrix();
            let mut m_ref = [[0.0_f32; 6]; 6];
            for q in 0..4 {
                let j = arc.jacobian(GL4_NODES[q]);
                let w = 0.5 * GL4_WEIGHTS[q];
                for r in 0..6 {
                    for c in 0..6 {
                        m_ref[r][c] += w * (j[0][r] * j[0][c] + j[1][r] * j[1][c]);
                    }
                }
            }
            for r in 0..6 {
                for c in 0..6 {
                    assert!(
                        (m_opt[r][c] - m_ref[r][c]).abs() <= 1e-3 * m_ref[r][c].abs().max(1.0),
                        "mass[{r}][{c}] mismatch at ({u},{v}): opt={} ref={}",
                        m_opt[r][c],
                        m_ref[r][c]
                    );
                }
            }

            // Compare incremental-angle flatten against direct eval(s)
            let mut pts = Vec::new();
            arc.flatten(&mut pts);
            let n = pts.len();
            for (i, &pt) in pts.iter().enumerate() {
                let s = -1.0 + 2.0 * (i as f32) / (n as f32);
                let expected = arc.eval(s);
                assert!(
                    (pt - expected).length() < 1e-3,
                    "flatten pt[{i}] mismatch at ({u},{v}): got {pt}, expected {expected}"
                );
            }
        }
    }
}
