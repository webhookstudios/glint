//! The phone's looks: desktop Glint's built-in looks plus more that are quick to try on a phone,
//! each in a group, and a strength that eases a look in from nothing to full.

use glint_core::develop::{self, Edit};

pub struct Look {
    pub name: &'static str,
    pub group: &'static str,
    pub edit: Edit,
}

/// Group names in the order the phone shows them.
pub const GROUPS: [&str; 6] = ["Everyday", "Warm", "Cool", "Vintage", "Cinematic", "Black & white"];

fn group_of_builtin(name: &str) -> &'static str {
    match name {
        "Warm glow" | "Golden hour" => "Warm",
        "Cool fade" => "Cool",
        "Soft matte" | "Film" => "Vintage",
        "Black & white" | "Deep mono" => "Black & white",
        _ => "Everyday",
    }
}

/// HSL bands: red, orange, yellow, green, aqua, blue, purple, magenta.
fn hsl(bands: &[(usize, [f32; 3])]) -> [[f32; 3]; 8] {
    let mut h = [[0.0; 3]; 8];
    for (i, v) in bands {
        h[*i] = *v;
    }
    h
}

fn extras() -> Vec<Look> {
    let d = Edit::default;
    let l = |name, group, edit| Look { name, group, edit };
    vec![
        // Everyday
        l("Vivid", "Everyday", Edit { vibrance: 45.0, saturation: 12.0, contrast: 15.0, clarity: 15.0, ..d() }),
        l("Clean", "Everyday", Edit { exposure: 0.1, contrast: 8.0, clarity: 12.0, sharpen: 22.0, vibrance: 10.0, highlights: -10.0, ..d() }),
        l("Bright", "Everyday", Edit { exposure: 0.4, shadows: 30.0, highlights: -18.0, whites: 10.0, vibrance: 8.0, ..d() }),
        l("Crisp", "Everyday", Edit { clarity: 30.0, contrast: 18.0, sharpen: 35.0, highlights: -12.0, shadows: 8.0, ..d() }),
        l("Lush", "Everyday", Edit { vibrance: 20.0, contrast: 10.0, hsl: hsl(&[(2, [-8.0, 15.0, 0.0]), (3, [-6.0, 30.0, -12.0]), (4, [0.0, 15.0, 0.0])]), ..d() }),
        // Warm
        l("Sunset", "Warm", Edit { temp: 32.0, tint: 10.0, vibrance: 20.0, highlights: -20.0, grade: [[280.0, 12.0, 0.0], [0.0, 0.0, 0.0], [30.0, 30.0, 0.0]], vignette: -15.0, ..d() }),
        l("Honey", "Warm", Edit { temp: 22.0, saturation: -5.0, blacks: 15.0, contrast: 6.0, grade: [[0.0, 0.0, 0.0], [45.0, 16.0, 0.0], [0.0, 0.0, 0.0]], ..d() }),
        l("Pastel", "Warm", Edit { exposure: 0.2, contrast: -15.0, saturation: -25.0, blacks: 25.0, temp: 6.0, grade: [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [330.0, 10.0, 0.0]], ..d() }),
        // Cool
        l("Arctic", "Cool", Edit { temp: -30.0, exposure: 0.15, saturation: -15.0, whites: 10.0, blacks: 10.0, ..d() }),
        l("Ocean", "Cool", Edit { temp: -12.0, vibrance: 15.0, hsl: hsl(&[(4, [0.0, 20.0, -5.0]), (5, [0.0, 25.0, -10.0])]), ..d() }),
        l("Moonlight", "Cool", Edit { temp: -35.0, tint: 5.0, exposure: -0.3, saturation: -25.0, contrast: 10.0, vignette: -25.0, ..d() }),
        // Vintage
        l("Faded", "Vintage", Edit { curves: [vec![[0.0, 0.12], [1.0, 0.92]], vec![], vec![], vec![]], saturation: -20.0, contrast: -8.0, ..d() }),
        l("Retro", "Vintage", Edit { saturation: -12.0, blacks: 22.0, grade: [[180.0, 15.0, 0.0], [0.0, 0.0, 0.0], [50.0, 25.0, 0.0]], vignette: -20.0, ..d() }),
        l("Instant", "Vintage", Edit { curves: [vec![[0.0, 0.08], [0.5, 0.52], [1.0, 0.95]], vec![], vec![], vec![[0.0, 0.06], [1.0, 0.94]]], temp: 10.0, tint: -6.0, saturation: -10.0, grade: [[0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [60.0, 15.0, 0.0]], vignette: -10.0, ..d() }),
        l("Antique", "Vintage", Edit { saturation: -70.0, temp: 25.0, blacks: 15.0, contrast: -5.0, grade: [[0.0, 0.0, 0.0], [35.0, 40.0, 0.0], [0.0, 0.0, 0.0]], vignette: -20.0, ..d() }),
        // Cinematic
        l("Teal & orange", "Cinematic", Edit { contrast: 15.0, grade: [[190.0, 30.0, 0.0], [0.0, 0.0, 0.0], [30.0, 28.0, 0.0]], hsl: hsl(&[(1, [0.0, 10.0, 0.0]), (5, [-10.0, 0.0, 0.0])]), ..d() }),
        l("Moody", "Cinematic", Edit { exposure: -0.2, contrast: 20.0, highlights: -30.0, shadows: -10.0, saturation: -20.0, clarity: 15.0, grade: [[210.0, 10.0, 0.0], [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]], vignette: -25.0, ..d() }),
        l("Night city", "Cinematic", Edit { temp: -15.0, tint: 8.0, contrast: 18.0, vibrance: 20.0, grade: [[230.0, 25.0, 0.0], [0.0, 0.0, 0.0], [300.0, 10.0, 0.0]], ..d() }),
        l("Bleach", "Cinematic", Edit { saturation: -40.0, contrast: 35.0, clarity: 20.0, highlights: -10.0, ..d() }),
        // Black & white
        l("Soft mono", "Black & white", Edit { bw: true, contrast: -15.0, blacks: 20.0, highlights: -10.0, ..d() }),
        l("High key", "Black & white", Edit { bw: true, exposure: 0.5, contrast: -10.0, shadows: 40.0, whites: 20.0, ..d() }),
        l("Silver", "Black & white", Edit { bw: true, contrast: 10.0, highlights: -20.0, whites: -10.0, blacks: 15.0, clarity: 10.0, ..d() }),
    ]
}

/// Every look, grouped in [`GROUPS`] order.
pub fn all() -> Vec<Look> {
    let mut v: Vec<Look> = develop::builtin_presets().into_iter().map(|p| Look { name: p.name, group: group_of_builtin(p.name), edit: (p.edit)() }).collect();
    v.extend(extras());
    v.sort_by_key(|l| GROUPS.iter().position(|g| *g == l.group).unwrap_or(GROUPS.len()));
    v
}

pub fn find(name: &str) -> Option<Look> {
    all().into_iter().find(|l| l.name == name)
}

/// The look eased from no change (0) to full strength (1). Black and white stays on at any strength.
pub fn at_strength(e: &Edit, k: f32) -> Edit {
    let k = k.clamp(0.0, 1.0);
    let mut grade = e.grade;
    for g in &mut grade {
        g[1] *= k;
        g[2] *= k;
    }
    let mut hsl = e.hsl;
    for b in &mut hsl {
        for v in b.iter_mut() {
            *v *= k;
        }
    }
    let curves = e.curves.clone().map(|c| c.into_iter().map(|[x, y]| [x, x + (y - x) * k]).collect());
    Edit {
        exposure: e.exposure * k,
        contrast: e.contrast * k,
        highlights: e.highlights * k,
        shadows: e.shadows * k,
        whites: e.whites * k,
        blacks: e.blacks * k,
        temp: e.temp * k,
        tint: e.tint * k,
        vibrance: e.vibrance * k,
        saturation: e.saturation * k,
        grade,
        grade_balance: e.grade_balance * k,
        hsl,
        clarity: e.clarity * k,
        curves,
        sharpen: e.sharpen * k,
        noise: e.noise * k,
        noise_color: e.noise_color * k,
        vignette: e.vignette * k,
        ..e.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_times_as_many_looks_with_unique_names() {
        let all = all();
        assert!(all.len() >= develop::builtin_presets().len() * 3, "{}", all.len());
        let mut names: Vec<_> = all.iter().map(|l| l.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
        assert!(all.iter().all(|l| !l.edit.is_default() && GROUPS.contains(&l.group)));
    }

    #[test]
    fn strength_zero_is_no_change() {
        let l = find("Faded").unwrap();
        let z = at_strength(&l.edit, 0.0);
        assert_eq!(z.contrast, 0.0);
        assert!(z.curves[0].iter().all(|[x, y]| (x - y).abs() < 1e-6));
        assert_eq!(at_strength(&l.edit, 1.0).saturation, l.edit.saturation);
    }
}
