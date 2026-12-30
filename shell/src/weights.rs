//! All the weights of a font that has them in one file.
//!
//! What iced draws words with only knows such a font by its usual weight. For bold words it took
//! another font that has a bold file, even one for code.

use iced::advanced::graphics::text::{cosmic_text::fontdb::Weight, font_system};

/// The weights that Bluecosm's screens use
const WEIGHTS: [Weight; 4] = [
    Weight::LIGHT,
    Weight::MEDIUM,
    Weight::SEMIBOLD,
    Weight::BOLD,
];

/// Lets words in this font have every weight. A font without them looks the same in each, which is
/// still better than another font.
pub fn fill(name: &str) {
    let mut fonts = font_system()
        .write()
        .expect("nothing fails while it holds this");
    let faces = fonts.raw().db_mut();
    let mut own: Vec<_> = faces.faces().cloned().collect();
    own.retain(|face| face.families.iter().any(|(family, _)| family == name));
    for weight in WEIGHTS {
        if own.iter().any(|face| face.weight == weight) {
            continue;
        }
        for face in own.iter().filter(|face| face.weight == Weight::NORMAL) {
            let mut face = face.clone();
            face.weight = weight;
            faces.push_face_info(face);
        }
    }
}
