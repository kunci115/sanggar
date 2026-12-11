//! A bounding-volume hierarchy over the faces of a mesh, to find what a ray hits first.

use crate::Mesh;

type V = [f32; 3];

/// The difference of two points.
///
/// # Complexity
/// O(1).
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The cross product.
///
/// # Complexity
/// O(1).
pub(crate) fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The dot product.
///
/// # Complexity
/// O(1).
pub(crate) fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// What a ray hit: the face, the distance along the ray, and the weights of the face's second
/// and third corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// Which face.
    pub face: usize,
    /// How far along the ray, in its own length.
    pub t: f32,
    /// The weight of the face's second corner.
    pub u: f32,
    /// The weight of the face's third corner.
    pub v: f32,
}

struct Node {
    low: V,
    high: V,
    /// For a leaf the first face and for a branch the right child; the left child follows.
    start: u32,
    /// The faces of a leaf, or 0 for a branch.
    count: u32,
}

/// The faces of a mesh, boxed so that a ray skips most of them.
pub struct Bvh<'a> {
    mesh: &'a Mesh,
    nodes: Vec<Node>,
    order: Vec<u32>,
}

const LEAF: usize = 4;

impl<'a> Bvh<'a> {
    /// Builds the hierarchy by splitting the faces at the middle of their longest spread.
    ///
    /// # Complexity
    /// O(n log n) in the faces.
    pub fn new(mesh: &'a Mesh) -> Self {
        let mut order: Vec<u32> = (0..mesh.triangles.len() as u32).collect();
        let centre = |f: u32| {
            let t = mesh.triangles[f as usize];
            let p = |i: u32| mesh.positions[i as usize];
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            [
                (a[0] + b[0] + c[0]) / 3.0,
                (a[1] + b[1] + c[1]) / 3.0,
                (a[2] + b[2] + c[2]) / 3.0,
            ]
        };
        let mut nodes = Vec::new();
        let len = order.len();
        Self::build(mesh, &mut order, 0, len, &mut nodes, &centre);
        Bvh { mesh, nodes, order }
    }

    /// Builds the node for `order[from..to]` and its children. Its index.
    ///
    /// # Complexity
    /// O(n log n) in the faces of the range.
    fn build(
        mesh: &Mesh,
        order: &mut [u32],
        from: usize,
        to: usize,
        nodes: &mut Vec<Node>,
        centre: &dyn Fn(u32) -> V,
    ) -> usize {
        let (mut low, mut high) = ([f32::MAX; 3], [f32::MIN; 3]);
        let (mut clow, mut chigh) = ([f32::MAX; 3], [f32::MIN; 3]);
        for &f in &order[from..to] {
            for i in mesh.triangles[f as usize] {
                let p = mesh.positions[i as usize];
                for a in 0..3 {
                    low[a] = low[a].min(p[a]);
                    high[a] = high[a].max(p[a]);
                }
            }
            let c = centre(f);
            for a in 0..3 {
                clow[a] = clow[a].min(c[a]);
                chigh[a] = chigh[a].max(c[a]);
            }
        }
        let at = nodes.len();
        nodes.push(Node {
            low,
            high,
            start: from as u32,
            count: (to - from) as u32,
        });
        if to - from <= LEAF {
            return at;
        }
        let axis = (0..3)
            .max_by(|a, b| (chigh[*a] - clow[*a]).total_cmp(&(chigh[*b] - clow[*b])))
            .unwrap_or(0);
        let middle = from + (to - from) / 2;
        order[from..to].select_nth_unstable_by(middle - from, |a, b| {
            centre(*a)[axis].total_cmp(&centre(*b)[axis])
        });
        Self::build(mesh, order, from, middle, nodes, centre);
        let right = Self::build(mesh, order, middle, to, nodes, centre);
        nodes[at].start = right as u32;
        nodes[at].count = 0;
        at
    }

    /// The first face the ray from `origin` along `direction` meets within `longest` (in lengths
    /// of `direction`), whichever side it is met from.
    ///
    /// # Complexity
    /// O(log n) in the faces for most rays.
    pub fn closest(&self, origin: V, direction: V, longest: f32) -> Option<Hit> {
        let inverse = direction.map(|d| if d.abs() > 1.0e-20 { 1.0 / d } else { 1.0e20 });
        let mut best: Option<Hit> = None;
        let mut reach = longest;
        let mut stack = vec![0usize];
        while let Some(i) = stack.pop() {
            let node = &self.nodes[i];
            let (mut near, mut far) = (0.0f32, reach);
            for a in 0..3 {
                let t0 = (node.low[a] - origin[a]) * inverse[a];
                let t1 = (node.high[a] - origin[a]) * inverse[a];
                near = near.max(t0.min(t1));
                far = far.min(t0.max(t1));
            }
            if near > far {
                continue;
            }
            if node.count == 0 {
                stack.push(node.start as usize);
                stack.push(i + 1);
                continue;
            }
            for k in node.start..node.start + node.count {
                let face = self.order[k as usize] as usize;
                if let Some(hit) = self.cross_face(face, origin, direction, reach) {
                    reach = hit.t;
                    best = Some(hit);
                }
            }
        }
        best
    }

    /// Where the ray meets one face, if it does within `longest`.
    ///
    /// # Complexity
    /// O(1).
    fn cross_face(&self, face: usize, origin: V, direction: V, longest: f32) -> Option<Hit> {
        let t = self.mesh.triangles[face];
        let p = |i: u32| self.mesh.positions[i as usize];
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let (e1, e2) = (sub(b, a), sub(c, a));
        let h = cross(direction, e2);
        let det = dot(e1, h);
        if det.abs() < 1.0e-20 {
            return None;
        }
        let f = 1.0 / det;
        let s = sub(origin, a);
        let u = f * dot(s, h);
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = cross(s, e1);
        let v = f * dot(direction, q);
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let distance = f * dot(e2, q);
        (distance >= 0.0 && distance <= longest).then_some(Hit {
            face,
            t: distance,
            u,
            v,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ray_finds_the_nearest_of_two_planes_and_misses_beside_them() {
        let mut mesh = Mesh::default();
        for z in [1.0f32, 3.0] {
            let base = mesh.positions.len() as u32;
            mesh.positions
                .extend([[0.0, 0.0, z], [4.0, 0.0, z], [0.0, 4.0, z]]);
            mesh.uvs.extend([[0.0; 2]; 3]);
            mesh.triangles.push([base, base + 1, base + 2]);
        }
        // More faces so that the tree has branches.
        for k in 0..20 {
            let base = mesh.positions.len() as u32;
            let x = 10.0 + k as f32;
            mesh.positions
                .extend([[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]]);
            mesh.uvs.extend([[0.0; 2]; 3]);
            mesh.triangles.push([base, base + 1, base + 2]);
        }
        let bvh = Bvh::new(&mesh);
        let hit = bvh
            .closest([1.0, 1.0, 0.0], [0.0, 0.0, 1.0], 10.0)
            .unwrap_or(Hit {
                face: 99,
                t: 0.0,
                u: 0.0,
                v: 0.0,
            });
        assert_eq!(hit.face, 0);
        assert!((hit.t - 1.0).abs() < 1e-5);
        assert!(
            bvh.closest([1.0, 1.0, 0.0], [0.0, 0.0, 1.0], 0.5).is_none(),
            "too short"
        );
        assert!(
            bvh.closest([5.0, 5.0, 0.0], [0.0, 0.0, 1.0], 10.0)
                .is_none(),
            "beside"
        );
        let back = bvh.closest([1.0, 1.0, 2.0], [0.0, 0.0, -1.0], 10.0);
        assert_eq!(back.map(|h| h.face), Some(0), "from the other side");
    }
}
