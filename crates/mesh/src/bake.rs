//! Baking: the colour and the fine surface of a dense mesh are copied into pictures that wrap the
//! light mesh, so the light mesh can look like the dense one.

use image::RgbImage;
use rayon::prelude::*;

use crate::Mesh;
use crate::bvh::{Bvh, cross, dot};
use crate::topology::smooth_normals;

/// The pictures baked for a light mesh.
pub struct Baked {
    /// The colour, where 0 is the top row.
    pub albedo: RgbImage,
    /// The surface direction in each texel's own frame (x along u, y along v, z out), the way
    /// glTF and Blender read a normal map.
    pub normal: RgbImage,
    /// Roughness in green and metal in blue, the way glTF packs them, when the dense model had
    /// such a picture.
    pub material: Option<RgbImage>,
}

/// How far a ray starts above the light surface, and the share of the dense mesh's diagonal that
/// is. It must clear the bumps of the dense mesh above the light one.
const CAGE: f32 = 0.012;

/// Texels, written as a face and the weights of its second and third corner.
type Cover = Vec<Option<(u32, [f32; 2])>>;

/// Which face covers each texel centre of a `size` square picture, found by walking the faces
/// through their texture coordinates. A face too small to cover a centre takes the texel under
/// its middle if that is free, so that the filling does not borrow from another chart.
///
/// # Complexity
/// O(n + s^2) in the faces and the texels.
fn cover(mesh: &Mesh, size: usize) -> Cover {
    let mut at: Cover = vec![None; size * size];
    let scale = size as f32;
    let texel = |uv: [f32; 2]| [uv[0] * scale, (1.0 - uv[1]) * scale];
    let mut missed = Vec::new();
    for (face, t) in mesh.triangles.iter().enumerate() {
        let [a, b, c] = t.map(|i| texel(mesh.uvs[i as usize]));
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if area.abs() < 1.0e-9 {
            continue;
        }
        let low = [a[0].min(b[0]).min(c[0]), a[1].min(b[1]).min(c[1])];
        let high = [a[0].max(b[0]).max(c[0]), a[1].max(b[1]).max(c[1])];
        let (x0, x1) = (
            (low[0].floor().max(0.0)) as usize,
            (high[0].ceil().min(scale)) as usize,
        );
        let (y0, y1) = (
            (low[1].floor().max(0.0)) as usize,
            (high[1].ceil().min(scale)) as usize,
        );
        let mut any = false;
        for y in y0..y1.min(size) {
            for x in x0..x1.min(size) {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let w1 = ((p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1])) / area;
                let w2 = ((b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1])) / area;
                let eps = -1.0e-4;
                if w1 >= eps && w2 >= eps && w1 + w2 <= 1.0 - eps {
                    let slot = &mut at[y * size + x];
                    if slot.is_none() {
                        *slot = Some((face as u32, [w1, w2]));
                    }
                    any = true;
                }
            }
        }
        if !any {
            missed.push((
                face,
                [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0],
            ));
        }
    }
    for (face, middle) in missed {
        let (x, y) = (
            (middle[0] as usize).min(size - 1),
            (middle[1] as usize).min(size - 1),
        );
        let slot = &mut at[y * size + x];
        if slot.is_none() {
            *slot = Some((face as u32, [1.0 / 3.0, 1.0 / 3.0]));
        }
    }
    at
}

/// The colour of `picture` at `uv` (0 at the bottom), blended between the four nearest texels.
///
/// # Complexity
/// O(1).
fn sample(picture: &RgbImage, uv: [f32; 2]) -> [f32; 3] {
    let (w, h) = (picture.width() as usize, picture.height() as usize);
    let x = (uv[0].rem_euclid(1.0) * w as f32 - 0.5).max(0.0);
    let y = ((1.0 - uv[1]).rem_euclid(1.0) * h as f32 - 0.5).max(0.0);
    let (x0, y0) = ((x as usize).min(w - 1), (y as usize).min(h - 1));
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| picture.get_pixel(x as u32, y as u32).0.map(f32::from);
    let (p00, p10, p01, p11) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    std::array::from_fn(|k| {
        let top = p00[k] * (1.0 - fx) + p10[k] * fx;
        let bottom = p01[k] * (1.0 - fx) + p11[k] * fx;
        top * (1.0 - fy) + bottom * fy
    })
}

/// A unit vector along `v`.
///
/// # Complexity
/// O(1).
fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = dot(v, v).sqrt();
    if length > 0.0 {
        v.map(|x| x / length)
    } else {
        [0.0, 0.0, 1.0]
    }
}

/// The frame of a light face in its texture: where u grows and where v grows, made square to
/// each other and to `n`.
///
/// # Complexity
/// O(1).
fn frame(mesh: &Mesh, face: usize, n: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let t = mesh.triangles[face];
    let (p, uv) = (&mesh.positions, &mesh.uvs);
    let [a, b, c] = t.map(|i| i as usize);
    let sub = |x: [f32; 3], y: [f32; 3]| [x[0] - y[0], x[1] - y[1], x[2] - y[2]];
    let (e1, e2) = (sub(p[b], p[a]), sub(p[c], p[a]));
    let (d1, d2) = (
        [uv[b][0] - uv[a][0], uv[b][1] - uv[a][1]],
        [uv[c][0] - uv[a][0], uv[c][1] - uv[a][1]],
    );
    let det = d1[0] * d2[1] - d2[0] * d1[1];
    let tangent = if det.abs() < 1.0e-12 {
        cross(n, [0.0, 0.0, 1.0])
    } else {
        let r = 1.0 / det;
        [
            (e1[0] * d2[1] - e2[0] * d1[1]) * r,
            (e1[1] * d2[1] - e2[1] * d1[1]) * r,
            (e1[2] * d2[1] - e2[2] * d1[1]) * r,
        ]
    };
    let along = dot(tangent, n);
    let tangent = unit([
        tangent[0] - n[0] * along,
        tangent[1] - n[1] * along,
        tangent[2] - n[2] * along,
    ]);
    (tangent, cross(n, tangent))
}

/// What one texel gets: a colour and a normal, or nothing where the dense mesh was not met.
type Texel = Option<([u8; 3], [u8; 3], [u8; 3])>;

/// Bakes the colour and the surface of `high` (whose colours come from `colour`, if any) into
/// pictures of `size` by `size` that wrap `low`. Rays go from just above the light surface
/// straight down onto the dense one. The edges of every chart are grown outward so that the
/// picture does not show a seam when it is filtered.
///
/// # Complexity
/// O(s^2 log n) in the texels and the dense faces; the rays run on all cores.
pub fn bake(low: &Mesh, high: &Mesh, colour: Option<&RgbImage>, size: u32) -> Baked {
    bake_with(low, high, colour, None, size)
}

/// Like `bake`, and also copies `material` (roughness in green, metal in blue, with the same
/// texture coordinates as the colour) when there is one.
///
/// # Complexity
/// O(s^2 log n) in the texels and the dense faces; the rays run on all cores.
pub fn bake_with(
    low: &Mesh,
    high: &Mesh,
    colour: Option<&RgbImage>,
    material: Option<&RgbImage>,
    size: u32,
) -> Baked {
    let shade = |spot: &Spot| {
        let rgb = match colour {
            Some(picture) => sample(picture, spot.uv),
            None => [153.0; 3],
        };
        let surface = match material {
            Some(picture) => sample(picture, spot.uv),
            None => [0.0; 3],
        };
        Some((rgb, surface))
    };
    bake_core(low, high, size, material.is_some(), &shade)
}

/// What a shader says about one place: its colour and its material, each 0 to 255.
pub type Shaded = Option<([f32; 3], [f32; 3])>;

/// Where a ray from the light mesh met the dense one.
pub struct Spot {
    /// The point on the dense surface.
    pub point: [f32; 3],
    /// The smooth normal of the dense surface there.
    pub normal: [f32; 3],
    /// Its texture coordinates, if the dense mesh has any.
    pub uv: [f32; 2],
}

/// Bakes by letting `shade` say what colour (0 to 255 each) and what material (roughness in
/// green, metal in blue) lie at each place the rays meet `high`. A texel for which it says
/// nothing is filled in from the others. The surface detail is copied from `high` itself.
///
/// # Complexity
/// O(s^2 log n) in the texels and the dense faces; the rays run on all cores.
pub fn bake_core(
    low: &Mesh,
    high: &Mesh,
    size: u32,
    material: bool,
    shade: &(dyn Fn(&Spot) -> Shaded + Sync),
) -> Baked {
    let side = size as usize;
    let covered = cover(low, side);
    let (normals_low, normals_high) = (smooth_normals(low), smooth_normals(high));
    let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &high.positions {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let diagonal = (0..3).map(|a| (hi[a] - lo[a]).powi(2)).sum::<f32>().sqrt();
    let cage = CAGE * diagonal;
    let bvh = Bvh::new(high);
    let texels: Vec<Texel> = covered
        .par_iter()
        .map(|slot| {
            let (face, [w1, w2]) = (*slot)?;
            let w = [1.0 - w1 - w2, w1, w2];
            let t = low.triangles[face as usize].map(|i| i as usize);
            let mix = |values: &dyn Fn(usize) -> [f32; 3]| {
                let mut out = [0.0f32; 3];
                for k in 0..3 {
                    let v = values(t[k]);
                    for a in 0..3 {
                        out[a] += w[k] * v[a];
                    }
                }
                out
            };
            let p = mix(&|i| low.positions[i]);
            let n = unit(mix(&|i| normals_low[i]));
            let origin = [p[0] + n[0] * cage, p[1] + n[1] * cage, p[2] + n[2] * cage];
            let hit = bvh.closest(origin, n.map(|x| -x), 2.0 * cage)?;
            let h = high.triangles[hit.face].map(|i| i as usize);
            let hw = [1.0 - hit.u - hit.v, hit.u, hit.v];
            let blend = |values: &dyn Fn(usize) -> [f32; 3]| {
                let mut out = [0.0f32; 3];
                for k in 0..3 {
                    let v = values(h[k]);
                    for a in 0..3 {
                        out[a] += hw[k] * v[a];
                    }
                }
                out
            };
            let uv = {
                let mut out = [0.0f32; 2];
                for k in 0..3 {
                    out[0] += hw[k] * high.uvs[h[k]][0];
                    out[1] += hw[k] * high.uvs[h[k]][1];
                }
                out
            };
            let hn = unit(blend(&|i| normals_high[i]));
            let point = blend(&|i| high.positions[i]);
            let (rgb, surface) = shade(&Spot {
                point,
                normal: hn,
                uv,
            })?;
            let (tangent, bitangent) = frame(low, face as usize, n);
            let local = [dot(hn, tangent), dot(hn, bitangent), dot(hn, n)];
            let to_byte = |x: f32| (x.clamp(0.0, 255.0) + 0.5) as u8;
            Some((
                rgb.map(to_byte),
                local.map(|x| to_byte((x * 0.5 + 0.5) * 255.0)),
                surface.map(to_byte),
            ))
        })
        .collect();
    finish(texels, side, material)
}

/// Fills the texels no ray reached from the ones around them (Telea's method, radius 3 for the
/// colour and 1 for the others, as WanGP does) and makes the pictures.
///
/// # Complexity
/// O(s² log s) in the texels: each picture is one fast march.
fn finish(texels: Vec<Texel>, side: usize, material: bool) -> Baked {
    let total = side * side;
    let known: Vec<bool> = texels.iter().map(Option::is_some).collect();
    let mut planes = [
        vec![128u8; total * 3],
        { [128u8, 128, 255].repeat(total) },
        vec![0u8; total * 3],
    ];
    for (i, texel) in texels.iter().enumerate() {
        if let Some((a, n, m)) = texel {
            planes[0][i * 3..i * 3 + 3].copy_from_slice(a);
            planes[1][i * 3..i * 3 + 3].copy_from_slice(n);
            planes[2][i * 3..i * 3 + 3].copy_from_slice(m);
        }
    }
    let radii = [3.0, 1.0, 1.0];
    planes
        .par_iter_mut()
        .zip(radii.par_iter())
        .enumerate()
        .for_each(|(k, (plane, &radius))| {
            if k < 2 || material {
                crate::inpaint::telea(plane, &mut known.clone(), side, 3, radius);
            }
        });
    let make = |plane: &Vec<u8>| RgbImage::from_raw(side as u32, side as u32, plane.clone());
    let [albedo, normal, surface] = &planes;
    Baked {
        albedo: make(albedo).unwrap_or_default(),
        normal: make(normal).unwrap_or_default(),
        material: if material { make(surface) } else { None },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(z: f32) -> Mesh {
        Mesh {
            positions: vec![[0.0, 0.0, z], [1.0, 0.0, z], [1.0, 1.0, z], [0.0, 1.0, z]],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        }
    }

    #[test]
    fn a_picture_is_copied_from_a_dense_quad_onto_a_light_one_and_a_flat_surface_has_a_flat_normal()
    {
        // The dense one is half a unit under the light one and painted red on the left, blue on
        // the right.
        let high = quad(-0.01);
        let mut picture = RgbImage::new(8, 8);
        for (x, _, pixel) in picture.enumerate_pixels_mut() {
            *pixel = image::Rgb(if x < 4 { [255, 0, 0] } else { [0, 0, 255] });
        }
        let baked = bake(&quad(0.0), &high, Some(&picture), 16);
        assert_eq!(baked.albedo.dimensions(), (16, 16));
        assert_eq!(baked.albedo.get_pixel(2, 8).0, [255, 0, 0], "left is red");
        assert_eq!(
            baked.albedo.get_pixel(13, 8).0,
            [0, 0, 255],
            "right is blue"
        );
        let n = baked.normal.get_pixel(8, 8).0;
        assert!(
            n[0].abs_diff(128) <= 2 && n[1].abs_diff(128) <= 2 && n[2] >= 253,
            "{n:?}"
        );
    }

    #[test]
    fn roughness_and_metal_are_baked_when_the_dense_model_has_them() {
        let high = quad(-0.01);
        let mut surface = RgbImage::new(4, 4);
        surface
            .pixels_mut()
            .for_each(|p| *p = image::Rgb([0, 200, 100]));
        let with = bake_with(&quad(0.0), &high, None, Some(&surface), 8);
        let picture = with.material.unwrap();
        assert_eq!(picture.get_pixel(4, 4).0, [0, 200, 100]);
        assert!(bake(&quad(0.0), &high, None, 8).material.is_none());
    }

    #[test]
    fn texels_no_ray_reached_are_grown_from_their_neighbours() {
        // The dense quad covers only the left half of the light one.
        let mut high = quad(-0.01);
        for p in &mut high.positions {
            p[0] *= 0.5;
        }
        let baked = bake(&quad(0.0), &high, None, 16);
        assert_eq!(
            baked.albedo.get_pixel(15, 8).0,
            [153, 153, 153],
            "grown to the edge"
        );
    }

    #[test]
    fn a_face_too_small_for_any_texel_centre_still_takes_a_texel() {
        let mesh = Mesh {
            positions: vec![[0.0; 3], [0.1, 0.0, 0.0], [0.0, 0.1, 0.0]],
            uvs: vec![[0.51, 0.51], [0.52, 0.51], [0.51, 0.52]],
            triangles: vec![[0, 1, 2]],
        };
        let at = cover(&mesh, 16);
        assert_eq!(at.iter().flatten().count(), 1);
    }
}
