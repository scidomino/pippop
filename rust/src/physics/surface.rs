use super::vector::GraphVector;
use crate::graph::Graph;

const SURFACE_TENSION: f32 = 0.3;
/// Tiny regularizing stiffness on `eta = u + v` to prevent drift on completely flat walls (`sigma = 0`).
const FLAT_WALL_EPSILON: f32 = 1e-2;

/// Computes and applies surface tension forces (plus flat-wall eccentricity regularization)
/// to all vertices and elliptic-arc half-edge shape parameters.
pub fn update_force(graph: &Graph, force: &mut GraphVector) {
    for key in graph.vertices.keys() {
        for ekey in key.edge_keys() {
            let edge = graph.vertices.get_edge(ekey);
            let twin = edge.twin;
            if ekey >= twin {
                continue;
            }

            let arc = graph.vertices.get_arc(ekey);
            let lg = arc.length_and_grad();
            let reg = FLAT_WALL_EPSILON * (arc.u + arc.v);

            force.add_vertex(ekey.vertex, -SURFACE_TENSION * lg.dp0);
            force.add_vertex(twin.vertex, -SURFACE_TENSION * lg.dp1);
            force.add_edge(ekey, -SURFACE_TENSION * lg.du - reg);
            force.add_edge(twin, -SURFACE_TENSION * lg.dv - reg);
        }
    }
}
