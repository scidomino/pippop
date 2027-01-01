use super::bubble::BubbleKey;
use super::point::ScalarParam;
use super::vertex::VertexKey;
use macroquad::math::Vec2;
use std::ops::{Index, IndexMut};

/// An identifier for one of the three outgoing half-edges from a `Vertex`.
///
/// Because the graph is strictly trivalent, every vertex has exactly three slots.
/// Ordering is typically clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(u8)]
pub enum Slot {
    #[default]
    A = 0,
    B = 1,
    C = 2,
}

impl Slot {
    pub fn all() -> [Self; 3] {
        [Self::A, Self::B, Self::C]
    }

    pub fn next(self) -> Self {
        Self::all()[(self as usize + 1) % 3]
    }

    pub fn prev(self) -> Self {
        Self::all()[(self as usize + 2) % 3]
    }
}

impl Slot {
    pub const fn as_usize(self) -> usize {
        self as usize
    }
}

impl<T> Index<Slot> for [T; 3] {
    type Output = T;

    fn index(&self, slot: Slot) -> &Self::Output {
        &self[slot.as_usize()]
    }
}

impl<T> IndexMut<Slot> for [T; 3] {
    fn index_mut(&mut self, slot: Slot) -> &mut Self::Output {
        &mut self[slot.as_usize()]
    }
}

/// A unique identifier for a directed half-edge in the graph.
///
/// Instead of a global edge pool, edges are owned by their originating vertex.
/// The key is a combination of the origin `VertexKey` and a `Slot` (A, B, or C),
/// representing which of the three outgoing slots this edge occupies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct EdgeKey {
    pub vertex: VertexKey,
    pub slot: Slot,
}

impl EdgeKey {
    pub fn new(vertex: VertexKey, slot: Slot) -> Self {
        EdgeKey { vertex, slot }
    }

    // Returns the next edge key on the vertex in a clockwise direction
    pub fn next_on_vertex(&self) -> EdgeKey {
        EdgeKey {
            vertex: self.vertex,
            slot: self.slot.next(),
        }
    }

    // Returns the previous edge key on the vertex in a clockwise direction
    pub fn prev_on_vertex(&self) -> EdgeKey {
        EdgeKey {
            vertex: self.vertex,
            slot: self.slot.prev(),
        }
    }
}

/// A directed half-edge representing one side of a bubble wall.
///
/// In this half-edge data structure, every physical boundary between two
/// vertices is represented by two directed `Edge`s (twins) pointing in opposite
/// directions. Each directed edge owns one symmetric scalar shape parameter:
/// `u` on the forward edge and `v` on its twin.
#[derive(Debug, Clone, Default)]
pub struct Edge {
    /// Symmetric scalar shape parameter (`u` for this directed half-edge, `v` on its twin).
    pub shape: ScalarParam,
    /// The opposite half-edge pointing back toward this edge's origin vertex.
    pub twin: EdgeKey,
    /// The bubble bounded by this edge. By convention, traversing the edges
    /// of a bubble in a clockwise direction will have the bubble on the interior.
    pub bubble: BubbleKey,
    /// The cached signed area contribution of this directed edge's elliptic arc.
    pub area: f32,
    /// The cached area-weighted centroid contribution of this directed edge.
    pub centroid_contrib: Vec2,
    /// The flattened points of the elliptic arc (start-inclusive, end-exclusive).
    pub points: Vec<Vec2>,
}

impl Edge {
    pub fn new(shape: ScalarParam) -> Self {
        Edge {
            shape,
            twin: EdgeKey::default(),
            bubble: BubbleKey::default(),
            area: 0.0,
            centroid_contrib: Vec2::ZERO,
            points: Vec::new(),
        }
    }
}
