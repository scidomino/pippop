//! Custom Physics Engine
//!
//! Simulates 2D bubble clusters whose walls are symmetric elliptic arcs parameterized
//! by unbounded half-edge coordinates `(u, v)`.
//!
//! Each frame assembles ideal-gas pressure, surface tension, and centering gravity
//! forces, constructs the state-dependent per-edge mass matrices via 4-point
//! Gauss-Legendre quadrature, eliminates edge parameters via exact 2x2 block-Schur
//! reduction, and solves the sparse vertex Schur complement with block-Jacobi
//! Preconditioned Conjugate Gradient (PCG).

pub mod gravity;
pub mod pressure;
pub mod surface;
pub mod vector;

use crate::graph::edge::{EdgeKey, Slot};
use crate::graph::point::Point;
use crate::graph::vertex::VertexKey;
use crate::graph::Graph;
use crate::physics::vector::GraphVector;
use macroquad::math::{vec2, Mat2, Vec2};
use slotmap::SecondaryMap;

const FRICTION: f32 = 0.9;
const MAX_VELOCITY: f32 = 10.0;
const MAX_SHAPE_VELOCITY: f32 = 0.25;
const MAX_ETA_CLAMP: f32 = 2.5;

/// Relative and absolute diagonal inertia regularization on each edge's 2x2 mass block
/// (`mu_e = MU_REL * d^2 + MU_ABS`) to keep `A_e` strictly positive definite at `sigma = 0`
/// and on short walls.
const MU_REL: f32 = 1e-3;
const MU_ABS: f32 = 1e-2;
const PCG_ITERS: usize = 5;

#[derive(Clone, Copy, Default)]
struct EdgeSchur {
    a_inv_f: [f32; 2],
    ab: [[f32; 4]; 2],
}

pub fn advance_frame(graph: &mut Graph) {
    let mut force = GraphVector::new();

    pressure::update_force(graph, &mut force);
    surface::update_force(graph, &mut force);
    gravity::update_force(graph, &mut force);

    let (vertex_accels, edge_schur) = solve_vertex(graph, &force);
    let accels = solve_edge(graph, &vertex_accels, &edge_schur);

    accelerate(graph, &accels);
    graph.update_cache();
}

#[inline]
fn mat2_from_block(m: &[[f32; 4]; 4], r: usize, c: usize) -> Mat2 {
    Mat2::from_cols(
        vec2(m[r][c], m[r + 1][c]),
        vec2(m[r][c + 1], m[r + 1][c + 1]),
    )
}

#[inline]
fn safe_inv_mat2(m: Mat2) -> Mat2 {
    let det = m.determinant();
    if det.abs() < 1e-12 {
        Mat2::ZERO
    } else {
        m.inverse()
    }
}

fn apply_schur(
    graph: &Graph,
    diag: &SecondaryMap<VertexKey, Mat2>,
    off_diag: &SecondaryMap<VertexKey, [Mat2; 3]>,
    x: &SecondaryMap<VertexKey, Vec2>,
) -> SecondaryMap<VertexKey, Vec2> {
    let mut out = SecondaryMap::new();
    for (vkey, vertex) in &graph.vertices {
        let mut y = diag[vkey] * x[vkey];
        let off = &off_diag[vkey];
        for slot in Slot::all() {
            let neighbor = vertex.edges[slot].twin.vertex;
            y += off[slot] * x[neighbor];
        }
        out.insert(vkey, y);
    }
    out
}

fn dot_vertex_map(a: &SecondaryMap<VertexKey, Vec2>, b: &SecondaryMap<VertexKey, Vec2>) -> f32 {
    let mut sum = 0.0;
    for (k, &va) in a {
        sum += va.dot(b[k]);
    }
    sum
}

fn solve_vertex(
    graph: &Graph,
    force: &GraphVector,
) -> (
    SecondaryMap<VertexKey, Vec2>,
    SecondaryMap<VertexKey, [EdgeSchur; 3]>,
) {
    let mut diag: SecondaryMap<VertexKey, Mat2> = SecondaryMap::new();
    let mut off_diag: SecondaryMap<VertexKey, [Mat2; 3]> = SecondaryMap::new();
    let mut rhs: SecondaryMap<VertexKey, Vec2> = SecondaryMap::new();
    let mut edge_schur: SecondaryMap<VertexKey, [EdgeSchur; 3]> = SecondaryMap::new();

    for vkey in graph.vertices.keys() {
        diag.insert(vkey, Mat2::ZERO);
        off_diag.insert(vkey, [Mat2::ZERO; 3]);
        rhs.insert(vkey, force.get_vertex(vkey));
        edge_schur.insert(vkey, [EdgeSchur::default(); 3]);
    }

    // Assemble per-edge 6x6 mass matrix and perform exact 2x2 Schur complement elimination
    for vkey in graph.vertices.keys() {
        for ekey in vkey.edge_keys() {
            let edge = graph.vertices.get_edge(ekey);
            let twin = edge.twin;
            if ekey >= twin {
                continue;
            }

            let arc = graph.vertices.get_arc(ekey);
            let d2 = arc.half_chord().length_squared();
            let mu = MU_REL * d2 + MU_ABS;
            let me = arc.local_mass_matrix();

            let a00 = me[0][0] + mu;
            let a01 = me[0][1];
            let a10 = me[1][0];
            let a11 = me[1][1] + mu;
            let det = a00 * a11 - a01 * a10;
            let inv_det = if det.abs() > 1e-12 { 1.0 / det } else { 0.0 };
            let ai00 = a11 * inv_det;
            let ai01 = -a01 * inv_det;
            let ai10 = -a10 * inv_det;
            let ai11 = a00 * inv_det;

            let mut ab = [[0.0_f32; 4]; 2];
            for c in 0..4 {
                ab[0][c] = ai00 * me[0][2 + c] + ai01 * me[1][2 + c];
                ab[1][c] = ai10 * me[0][2 + c] + ai11 * me[1][2 + c];
            }

            let mut se = [[0.0_f32; 4]; 4];
            for r in 0..4 {
                for c in 0..4 {
                    se[r][c] =
                        me[2 + r][2 + c] - (me[0][2 + r] * ab[0][c] + me[1][2 + r] * ab[1][c]);
                }
            }

            let vi = ekey.vertex;
            let vj = twin.vertex;
            diag[vi] += mat2_from_block(&se, 0, 0);
            diag[vj] += mat2_from_block(&se, 2, 2);
            off_diag[vi][ekey.slot] = mat2_from_block(&se, 0, 2);
            off_diag[vj][twin.slot] = mat2_from_block(&se, 2, 0);

            let fu = force.get_edge(ekey);
            let fv = force.get_edge(twin);
            let a_inv_f = [ai00 * fu + ai01 * fv, ai10 * fu + ai11 * fv];

            rhs[vi].x -= me[0][2] * a_inv_f[0] + me[1][2] * a_inv_f[1];
            rhs[vi].y -= me[0][3] * a_inv_f[0] + me[1][3] * a_inv_f[1];
            rhs[vj].x -= me[0][4] * a_inv_f[0] + me[1][4] * a_inv_f[1];
            rhs[vj].y -= me[0][5] * a_inv_f[0] + me[1][5] * a_inv_f[1];

            edge_schur[vi][ekey.slot] = EdgeSchur { a_inv_f, ab };
        }
    }

    // Solve S * x = rhs via block-Jacobi Preconditioned Conjugate Gradient (PCG)
    let mut d_inv: SecondaryMap<VertexKey, Mat2> = SecondaryMap::new();
    let mut x: SecondaryMap<VertexKey, Vec2> = SecondaryMap::new();
    for vkey in graph.vertices.keys() {
        let inv = safe_inv_mat2(diag[vkey]);
        d_inv.insert(vkey, inv);
        x.insert(vkey, inv * rhs[vkey]);
    }

    let sx = apply_schur(graph, &diag, &off_diag, &x);
    let mut r: SecondaryMap<VertexKey, Vec2> = SecondaryMap::new();
    let mut z: SecondaryMap<VertexKey, Vec2> = SecondaryMap::new();
    let mut p: SecondaryMap<VertexKey, Vec2> = SecondaryMap::new();
    for vkey in graph.vertices.keys() {
        let rv = rhs[vkey] - sx[vkey];
        let zv = d_inv[vkey] * rv;
        r.insert(vkey, rv);
        z.insert(vkey, zv);
        p.insert(vkey, zv);
    }

    let mut rz_old = dot_vertex_map(&r, &z);
    for _ in 0..PCG_ITERS {
        if rz_old < 1e-12 {
            break;
        }
        let ap = apply_schur(graph, &diag, &off_diag, &p);
        let pap = dot_vertex_map(&p, &ap);
        if pap <= 1e-12 {
            break;
        }
        let alpha = rz_old / pap;
        for vkey in graph.vertices.keys() {
            x[vkey] += alpha * p[vkey];
            r[vkey] -= alpha * ap[vkey];
            z[vkey] = d_inv[vkey] * r[vkey];
        }
        let rz_new = dot_vertex_map(&r, &z);
        let beta = rz_new / rz_old;
        for vkey in graph.vertices.keys() {
            p[vkey] = z[vkey] + beta * p[vkey];
        }
        rz_old = rz_new;
    }

    (x, edge_schur)
}

fn solve_edge(
    graph: &Graph,
    vertex_accels: &SecondaryMap<VertexKey, Vec2>,
    edge_schur: &SecondaryMap<VertexKey, [EdgeSchur; 3]>,
) -> GraphVector {
    let mut accels = GraphVector::new();
    for vkey in graph.vertices.keys() {
        accels.add_vertex(vkey, vertex_accels[vkey]);
        for ekey in vkey.edge_keys() {
            let twin = graph.vertices.get_edge(ekey).twin;
            if ekey >= twin {
                continue;
            }
            let es = &edge_schur[vkey][ekey.slot];
            let qi = vertex_accels[ekey.vertex];
            let qj = vertex_accels[twin.vertex];
            let qv = [qi.x, qi.y, qj.x, qj.y];

            let mut qu = es.a_inv_f[0];
            let mut qv_edge = es.a_inv_f[1];
            for c in 0..4 {
                qu -= es.ab[0][c] * qv[c];
                qv_edge -= es.ab[1][c] * qv[c];
            }
            accels.add_edge(ekey, qu);
            accels.add_edge(twin, qv_edge);
        }
    }
    accels
}

fn accelerate(graph: &mut Graph, accels: &GraphVector) {
    let vkeys: Vec<VertexKey> = graph.vertices.keys().collect();
    for &vkey in &vkeys {
        accelerate_point(&mut graph.vertices[vkey].point, accels.get_vertex(vkey));
    }

    for &vkey in &vkeys {
        for slot in Slot::all() {
            let ekey = EdgeKey::new(vkey, slot);
            let twin = graph.vertices.get_edge(ekey).twin;
            if ekey >= twin {
                continue;
            }

            let au = accels.get_edge(ekey);
            let av = accels.get_edge(twin);

            let u_shape = graph.vertices.get_edge(ekey).shape;
            let v_shape = graph.vertices.get_edge(twin).shape;

            let u_vel =
                (u_shape.velocity * FRICTION + au).clamp(-MAX_SHAPE_VELOCITY, MAX_SHAPE_VELOCITY);
            let v_vel =
                (v_shape.velocity * FRICTION + av).clamp(-MAX_SHAPE_VELOCITY, MAX_SHAPE_VELOCITY);

            let mut u_val = u_shape.value + u_vel;
            let mut v_val = v_shape.value + v_vel;

            // Keep log-aspect-ratio eta = u + v safely bounded without altering sigma = u - v
            let eta = u_val + v_val;
            if eta.abs() > MAX_ETA_CLAMP {
                let sigma = u_val - v_val;
                let clamped_eta = eta.clamp(-MAX_ETA_CLAMP, MAX_ETA_CLAMP);
                u_val = 0.5 * (clamped_eta + sigma);
                v_val = 0.5 * (clamped_eta - sigma);
            }

            let u_edge = graph.vertices.get_edge_mut(ekey);
            u_edge.shape.velocity = u_vel;
            u_edge.shape.value = u_val;

            let v_edge = graph.vertices.get_edge_mut(twin);
            v_edge.shape.velocity = v_vel;
            v_edge.shape.value = v_val;
        }
    }
}

fn accelerate_point(point: &mut Point, accel: Vec2) {
    // Cap velocity to prevent instability.
    point.velocity = (point.velocity * FRICTION + accel).clamp_length_max(MAX_VELOCITY);
    point.position += point.velocity;
}
