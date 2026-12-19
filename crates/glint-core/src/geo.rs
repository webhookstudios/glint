//! Places on the map: the built-in world outline (no internet needed), the projection that turns
//! longitude and latitude into map positions, and grouping of nearby photos.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Country outlines from Natural Earth (public domain), packed by `tools/make-map.py`.
static WORLD_BIN: &[u8] = include_bytes!("../data/world.bin");

/// The farthest north and south the map shows (the usual street-map limit).
pub const MAX_LAT: f64 = 85.0511;

/// The outline of the land.
pub struct World {
    /// Outer rings as (longitude, latitude) in degrees.
    pub rings: Vec<Vec<[f32; 2]>>,
    /// The land filled in, as triangles in map units (see `project`).
    pub tris: Vec<[[f32; 2]; 3]>,
}

pub fn world() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        let rings = parse(WORLD_BIN);
        let mut tris = Vec::new();
        for r in &rings {
            let pts: Vec<[f32; 2]> = r.iter().map(|p| [p[0], p[1].clamp(-MAX_LAT as f32, MAX_LAT as f32)]).collect();
            for t in triangulate(&pts) {
                let m = |i: usize| {
                    let q = project(pts[i][0] as f64, pts[i][1] as f64);
                    [q.0 as f32, q.1 as f32]
                };
                tris.push([m(t[0]), m(t[1]), m(t[2])]);
            }
        }
        World { rings, tris }
    })
}

fn parse(b: &[u8]) -> Vec<Vec<[f32; 2]>> {
    let rd = |o: usize| -> Option<u16> { Some(u16::from_le_bytes([*b.get(o)?, *b.get(o + 1)?])) };
    let n = rd(0).unwrap_or(0) as usize;
    let mut at = 2;
    let mut rings = Vec::with_capacity(n);
    for _ in 0..n {
        let Some(len) = rd(at) else { break };
        at += 2;
        let mut ring = Vec::with_capacity(len as usize);
        for _ in 0..len {
            let (Some(x), Some(y)) = (rd(at), rd(at + 2)) else { return rings };
            ring.push([x as i16 as f32 / 100.0, y as i16 as f32 / 100.0]);
            at += 4;
        }
        rings.push(ring);
    }
    rings
}

/// Longitude and latitude (degrees) to map units: x from 0 (180°W) to 1 (180°E), y from 0 (far
/// north) to 1 (far south), Mercator, so the world is one square.
pub fn project(lon: f64, lat: f64) -> (f64, f64) {
    let lat = lat.clamp(-MAX_LAT, MAX_LAT).to_radians();
    let x = (lon + 180.0) / 360.0;
    let y = 0.5 - (std::f64::consts::FRAC_PI_4 + lat / 2.0).tan().ln() / (2.0 * std::f64::consts::PI);
    (x, y)
}

/// The other way: map units back to (longitude, latitude).
pub fn unproject(x: f64, y: f64) -> (f64, f64) {
    let lon = x * 360.0 - 180.0;
    let lat = (2.0 * ((0.5 - y) * 2.0 * std::f64::consts::PI).exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees();
    (lon, lat)
}

/// Splits a simple polygon into triangles (ear clipping). Returns index triples.
pub fn triangulate(ring: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let n = ring.len();
    if n < 3 {
        return Vec::new();
    }
    let area2: f32 = (0..n).map(|i| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        a[0] * b[1] - b[0] * a[1]
    }).sum();
    let mut idx: Vec<usize> = if area2 >= 0.0 { (0..n).collect() } else { (0..n).rev().collect() };
    let cross = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let inside = |p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]| cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0;
    let mut out = Vec::with_capacity(n - 2);
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (ring[ia], ring[ib], ring[ic]);
            if cross(a, b, c) <= 0.0 {
                continue;
            }
            let blocked = idx.iter().any(|&j| j != ia && j != ib && j != ic && inside(ring[j], a, b, c) && ring[j] != a && ring[j] != b && ring[j] != c);
            if !blocked {
                out.push([ia, ib, ic]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // A flat or touching spot with no clean ear: cut off the first corner and go on.
            let m = idx.len();
            out.push([idx[m - 1], idx[0], idx[1]]);
            idx.remove(0);
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// A group of photos that sit close together on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    /// Middle of the group, in map units.
    pub x: f64,
    pub y: f64,
    pub ids: Vec<i64>,
}

/// Groups points (id, x, y in map units) that fall in the same square of side `cell` or whose
/// groups sit closer together than that. The groups come back in a steady order.
pub fn cluster(points: &[(i64, f64, f64)], cell: f64) -> Vec<Cluster> {
    let cell = cell.max(1e-9);
    let mut cells: HashMap<(i64, i64), (f64, f64, Vec<i64>)> = HashMap::new();
    for &(id, x, y) in points {
        let e = cells.entry(((x / cell).floor() as i64, (y / cell).floor() as i64)).or_insert((0.0, 0.0, Vec::new()));
        e.0 += x;
        e.1 += y;
        e.2.push(id);
    }
    let mut keys: Vec<_> = cells.keys().copied().collect();
    keys.sort_unstable();
    let grid: Vec<Cluster> = keys
        .into_iter()
        .map(|k| {
            let (sx, sy, ids) = cells.remove(&k).unwrap();
            let n = ids.len() as f64;
            Cluster { x: sx / n, y: sy / n, ids }
        })
        .collect();
    // Squares cut a crowd in two at their edges: join groups whose middles are closer than a pin.
    let mut order: Vec<usize> = (0..grid.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(grid[*i].ids.len()));
    let reach = cell * 0.9;
    let mut out: Vec<Cluster> = Vec::new();
    for i in order {
        let c = &grid[i];
        match out.iter_mut().find(|o| (o.x - c.x).hypot(o.y - c.y) < reach) {
            Some(o) => {
                let (a, b) = (o.ids.len() as f64, c.ids.len() as f64);
                o.x = (o.x * a + c.x * b) / (a + b);
                o.y = (o.y * a + c.y * b) / (a + b);
                o.ids.extend_from_slice(&c.ids);
            }
            None => out.push(c.clone()),
        }
    }
    out.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(ring: &[[f32; 2]]) -> f32 {
        let n = ring.len();
        ((0..n).map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1]).sum::<f32>() / 2.0).abs()
    }

    fn tri_area(ring: &[[f32; 2]], t: &[usize; 3]) -> f32 {
        let (a, b, c) = (ring[t[0]], ring[t[1]], ring[t[2]]);
        (((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])) / 2.0).abs()
    }

    #[test]
    fn the_projection_puts_known_places_where_they_belong_and_reverses() {
        let (x, y) = project(0.0, 0.0);
        assert!((x - 0.5).abs() < 1e-9 && (y - 0.5).abs() < 1e-9);
        let (x, _) = project(-180.0, 10.0);
        assert!(x.abs() < 1e-9);
        let (_, top) = project(0.0, 90.0);
        let (_, bottom) = project(0.0, -90.0);
        assert!(top.abs() < 1e-3 && (bottom - 1.0).abs() < 1e-3, "the map is square: {top} {bottom}");
        for (lon, lat) in [(-95.7, 40.1), (151.2, -33.9), (2.35, 48.86)] {
            let (x, y) = project(lon, lat);
            let (l2, a2) = unproject(x, y);
            assert!((l2 - lon).abs() < 1e-6 && (a2 - lat).abs() < 1e-6);
        }
    }

    #[test]
    fn a_notched_shape_is_split_into_triangles_that_cover_it_exactly() {
        // An L shape, area 3, wound either way.
        let l = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [1.0, 1.0], [1.0, 2.0], [0.0, 2.0]];
        for ring in [l.to_vec(), l.iter().rev().copied().collect::<Vec<_>>()] {
            let t = triangulate(&ring);
            assert_eq!(t.len(), 4);
            let total: f32 = t.iter().map(|t| tri_area(&ring, t)).sum();
            assert!((total - 3.0).abs() < 1e-4, "{total}");
        }
        assert!(triangulate(&[[0.0, 0.0], [1.0, 0.0]]).is_empty());
    }

    #[test]
    fn the_built_in_world_loads_and_every_country_ring_fills_in_fully() {
        let w = world();
        assert!(w.rings.len() > 200 && !w.tris.is_empty());
        for r in &w.rings {
            let clamped: Vec<[f32; 2]> = r.iter().map(|p| [p[0], p[1].clamp(-MAX_LAT as f32, MAX_LAT as f32)]).collect();
            let t = triangulate(&clamped);
            let total: f32 = t.iter().map(|t| tri_area(&clamped, t)).sum();
            let want = area(&clamped);
            assert!((total - want).abs() <= want * 0.02 + 1e-3, "ring of {} points: {total} vs {want}", r.len());
        }
        // Somewhere in the middle of Europe is land; the middle of the Pacific is not.
        let covers = |lon: f64, lat: f64| {
            let (x, y) = project(lon, lat);
            let p = [x as f32, y as f32];
            let side = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
            w.tris.iter().any(|t| {
                let (d1, d2, d3) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
                !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
            })
        };
        assert!(covers(10.0, 48.0) && covers(-100.0, 40.0) && covers(135.0, -25.0));
        assert!(!covers(-150.0, 0.0) && !covers(-30.0, -30.0));
    }

    #[test]
    fn nearby_photos_group_and_far_ones_do_not() {
        let pts = [(1, 0.100, 0.100), (2, 0.101, 0.1005), (3, 0.9, 0.9), (4, 0.1008, 0.1002)];
        let c = cluster(&pts, 0.01);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].ids, vec![1, 2, 4]);
        assert!((c[0].x - 0.1006).abs() < 0.001);
        assert_eq!(c[1].ids, vec![3]);
        assert_eq!(cluster(&pts, 0.0001).len(), 4);
        // Two photos either side of a square's edge are still one pin.
        let edge = [(1, 0.0999, 0.5), (2, 0.1001, 0.5), (3, 0.1002, 0.5)];
        assert_eq!(cluster(&edge, 0.01).len(), 1);
        assert!(cluster(&[], 0.1).is_empty());
    }
}
