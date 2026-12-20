// Camera colour lookup. Adapted from LightCraft (crates/raw/src/spectral.rs, MIT OR Apache-2.0);
// see licenses/NOTICE-camera-colour.txt.
//! Measured camera colour matrices for RAW files that carry none of their own (Canon, Nikon, Sony and so on).

#[path = "chart.rs"]
mod chart;
#[path = "table.rs"]
mod table;

/// A 3x3 matrix, row by row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat3(pub [[f64; 3]; 3]);

/// One camera's colour matrices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub make: &'static str,
    pub model: &'static str,
    /// DNG calibration-illuminant codes of the two matrices (17 = illuminant A, 21 = D65, 23 = D50).
    pub illuminant: [u16; 2],
    /// XYZ to camera under the two illuminants (DNG ColorMatrix1 and 2).
    pub color_matrix: [Mat3; 2],
    /// White-balanced camera to XYZ D50 (DNG ForwardMatrix1 and 2).
    pub forward_matrix: [Mat3; 2],
}

/// `(make, model as sold, table model)`: bodies using a table camera's data that rawtoaces-data's alias list
/// doesn't name, kept here because the table is generated. Fujifilm's 26.1 MP X-Trans CMOS 4 bodies use the X-T3's
/// or X-T4's sensor (X-T30 issue: a black-and-white Acros camera JPEG gives no colour to fit, and without matrices the photo
/// opened in the muted neutral fallback).
/// The GFX100S II has no measured data of its own: it borrows the GFX 100's matrices as the nearest medium-format
/// body in the table, which is closer than the neutral camera-RGB-approximately-sRGB fallback but not its own sensor.
const SAME_SENSOR: &[(&str, &str, &str)] = &[
    ("Fujifilm", "X-T30", "X-T3"),
    ("Fujifilm", "X-T30 II", "X-T3"),
    ("Fujifilm", "X-Pro3", "X-T3"),
    ("Fujifilm", "X100V", "X-T3"),
    ("Fujifilm", "X-S10", "X-T4"),
    ("Fujifilm", "X-E4", "X-T3"),
    ("Fujifilm", "X-S20", "X-T4"),
    ("Fujifilm", "X-M5", "X-T3"),
    ("Fujifilm", "GFX100S II", "GFX 100"),
    // Glint additions: bodies with no measured data of their own use the nearest 24 MP Canon APS-C row.
    // These are approximations, so their colour is close but not measured.
    ("Canon", "EOS 2000D", "EOS 200D"),
    ("Canon", "EOS Rebel T7", "EOS 200D"),
    ("Canon", "EOS Kiss X90", "EOS 200D"),
    ("Canon", "EOS 1500D", "EOS 200D"),
    ("Canon", "EOS 4000D", "EOS 200D"),
    ("Canon", "EOS Rebel T100", "EOS 200D"),
    ("Canon", "EOS 800D", "EOS 200D"),
    ("Canon", "EOS Rebel T7i", "EOS 200D"),
    ("Canon", "EOS 77D", "EOS 200D"),
    ("Canon", "EOS 9000D", "EOS 200D"),
    ("Canon", "EOS Kiss X9i", "EOS 200D"),
];

/// Model names compared without case, the brand, a leading `EOS` or a trailing `DIGITAL`
/// (Exif "Canon EOS 400D DIGITAL" is the table's "EOS 400D").
fn key(brand: &str, model: &str) -> String {
    let mut words: Vec<String> = model.split_whitespace().map(str::to_uppercase).collect();
    if words.first().is_some_and(|w| *w == brand) {
        words.remove(0);
    }
    if words.first().is_some_and(|w| w == "EOS") {
        words.remove(0);
    }
    if words.len() > 1 && words.last().is_some_and(|w| w == "DIGITAL") {
        words.pop();
    }
    words.join(" ")
}

/// First word of a make, upper case ("NIKON CORPORATION" → "NIKON").
fn brand(make: &str) -> String {
    make.split_whitespace().next().unwrap_or_default().to_uppercase()
}

/// The table's camera for a file's Exif make and model, directly or through an alias. Without a make, the model
/// alone must match.
pub fn find(make: Option<&str>, model: &str) -> Option<&'static Camera> {
    let make = make.map(brand).filter(|b| !b.is_empty());
    let same = |row_make: &str, row_model: &str| {
        let row_brand = brand(row_make);
        let wanted = key(&row_brand, model);
        make.as_ref().is_none_or(|m| *m == row_brand) && !wanted.is_empty() && key(&row_brand, row_model) == wanted
    };
    match table::ALIASES.iter().chain(SAME_SENSOR).find(|(m, alias, _)| same(m, alias)) {
        Some((m, _, target)) => table::CAMERAS.iter().find(|c| brand(c.make) == brand(m) && c.model == *target),
        None => cameras().find(|c| same(c.make, c.model)),
    }
}

/// The colour data a RAW file is developed with: what a table camera has, or what a DNG file carries.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Colors {
    /// DNG calibration-illuminant codes of the two matrices.
    pub illuminant: [u16; 2],
    pub color_matrix: [Option<[[f64; 3]; 3]>; 2],
    pub forward_matrix: [Option<[[f64; 3]; 3]>; 2],
}

impl Camera {
    pub fn colors(&self) -> Colors {
        Colors { illuminant: self.illuminant, color_matrix: self.color_matrix.map(|m| Some(m.0)), forward_matrix: self.forward_matrix.map(|m| Some(m.0)) }
    }
}

impl Colors {
    /// Whether there is anything to develop with (a matrix that is real numbers).
    pub fn is_usable(&self) -> bool {
        let ok = |m: &Option<[[f64; 3]; 3]>| m.is_some_and(|m| m.iter().flatten().all(|v| v.is_finite()) && m.iter().flatten().any(|v| *v != 0.0));
        self.color_matrix.iter().chain(&self.forward_matrix).any(ok)
    }
}

/// The colours a photo's saved camera choice stands for: its own saved data (a camera made from a
/// DNG file) or else the table camera of that name. None: automatic.
pub fn resolve(profile: Option<&str>, colors: Option<&str>) -> Option<Colors> {
    colors.and_then(|j| serde_json::from_str::<Colors>(j).ok()).filter(Colors::is_usable).or_else(|| profile.and_then(by_label).map(Camera::colors))
}

/// The name shown for a camera: brand and model, as `by_label` takes it back.
pub fn label(c: &Camera) -> String {
    format!("{} {}", c.make, c.model)
}

/// The table camera with this label (from `label`).
pub fn by_label(text: &str) -> Option<&'static Camera> {
    cameras().find(|c| label(c) == text)
}

/// Every camera, grouped by brand: brands A to Z, and each brand's models in natural order
/// (so "D80" comes before "D800").
pub fn brands() -> Vec<(&'static str, Vec<&'static Camera>)> {
    let mut out: Vec<(&'static str, Vec<&'static Camera>)> = Vec::new();
    for c in cameras() {
        match out.iter_mut().find(|(b, _)| b.eq_ignore_ascii_case(c.make)) {
            Some((_, v)) => v.push(c),
            None => out.push((c.make, vec![c])),
        }
    }
    out.sort_by_key(|(b, _)| b.to_lowercase());
    let natural = |s: &str| -> Vec<(bool, String)> {
        let mut parts: Vec<(bool, String)> = Vec::new();
        for ch in s.to_lowercase().chars() {
            let d = ch.is_ascii_digit();
            match parts.last_mut() {
                Some((pd, t)) if *pd == d => t.push(ch),
                _ => parts.push((d, ch.to_string())),
            }
        }
        parts.into_iter().map(|(d, t)| if d { (d, format!("{:0>8}", t)) } else { (d, t) }).collect()
    };
    for (_, v) in &mut out {
        v.sort_by_key(|c| natural(c.model));
        v.dedup_by_key(|c| c.model);
    }
    out
}

/// Every camera in the tables.
pub fn cameras() -> impl Iterator<Item = &'static Camera> {
    table::CAMERAS.iter().chain(chart::CAMERAS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exif_names_find_their_rows() {
        for (make, model, row) in [
            ("Canon", "Canon EOS 5D Mark III", "EOS 5D Mark III"),
            ("Canon", "Canon EOS 600D", "EOS 600D"),
            ("Canon", "Canon EOS DIGITAL REBEL XTi", "Digital Rebel XTi"),
            ("NIKON CORPORATION", "NIKON D850", "D850"),
            ("SONY", "ILCE-7M3", "ILCE-7M3"),
            ("FUJIFILM", "X-T4", "X-T4"),
        ] {
            assert_eq!(find(Some(make), model).map(|c| c.model), Some(row), "{make} {model}");
        }
    }

    #[test]
    fn rebel_t7_borrows_the_nearest_canon_row() {
        assert_eq!(find(Some("Canon"), "Canon EOS Rebel T7").map(|c| c.model), Some("EOS 200D"));
    }

    #[test]
    fn unknown_cameras_find_nothing() {
        assert_eq!(find(Some("Canon"), "Canon EOS 7D"), None);
        assert_eq!(find(None, ""), None);
    }

    #[test]
    fn every_row_has_real_matrices() {
        for c in cameras() {
            for m in c.forward_matrix {
                let white: Vec<f64> = m.0.iter().map(|r| r.iter().sum()).collect();
                assert!(white.iter().all(|v| v.is_finite() && *v > -0.5 && *v < 3.0), "{} {}", c.make, c.model);
            }
        }
    }

    #[test]
    fn cameras_group_by_brand_and_come_back_by_name() {
        let b = brands();
        assert!(b.len() > 5, "{} brands", b.len());
        assert!(b.windows(2).all(|w| w[0].0.to_lowercase() <= w[1].0.to_lowercase()), "brands A to Z");
        assert_eq!(b.iter().filter(|(n, _)| n.eq_ignore_ascii_case("Canon")).count(), 1, "one Canon group");
        let (_, nikons) = b.iter().find(|(n, _)| n.eq_ignore_ascii_case("Nikon")).expect("Nikon");
        let pos = |m: &str| nikons.iter().position(|c| c.model == m);
        if let (Some(a), Some(c)) = (pos("D80"), pos("D800")) {
            assert!(a < c, "D80 before D800");
        }
        let c = cameras().next().unwrap();
        assert_eq!(by_label(&label(c)).map(|x| x.model), Some(c.model));
        assert!(by_label("Nobody Nothing").is_none());
    }
}
