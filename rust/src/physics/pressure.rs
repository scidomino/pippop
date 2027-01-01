use super::vector::GraphVector;
use crate::graph::Graph;

const PRESSURE_TENSION: f32 = 0.04;
const MAX_PRESSURE_DIFF: f32 = 10.0;

/// Computes and applies ideal-gas pressure forces to all vertices and elliptic-arc
/// half-edge shape parameters in the graph.
pub fn update_force(graph: &Graph, force: &mut GraphVector) {
    for key in graph.vertices.keys() {
        for ekey in key.edge_keys() {
            let edge = graph.vertices.get_edge(ekey);
            let twin = edge.twin;
            if ekey >= twin {
                continue;
            }

            let arc = graph.vertices.get_arc(ekey);
            let twin_bubble = graph.vertices.get_edge(twin).bubble;

            let p1 = graph.bubbles[edge.bubble].get_pressure();
            let p2 = graph.bubbles[twin_bubble].get_pressure();
            let pressure_diff = (p1 - p2).clamp(-MAX_PRESSURE_DIFF, MAX_PRESSURE_DIFF);
            let pressure = pressure_diff * PRESSURE_TENSION;

            let grad = arc.area_grad();
            force.add_vertex(ekey.vertex, pressure * grad.dp0);
            force.add_vertex(twin.vertex, pressure * grad.dp1);
            force.add_edge(ekey, pressure * grad.du);
            force.add_edge(twin, pressure * grad.dv);
        }
    }
}
