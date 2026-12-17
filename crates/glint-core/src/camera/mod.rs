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
}
