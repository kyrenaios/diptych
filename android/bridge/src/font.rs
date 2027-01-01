//! Font files that the reader brings.

/// What a font file holds, from its own table of characters: Android would
/// hide the gaps by taking the missing letters from another font.
#[derive(uniffi::Record, Debug)]
pub struct FontReport {
    pub name: String,
    pub greek: bool,
    pub polytonic: bool,
    pub latin: bool,
    /// Some of the letters it lacks for polytonic Greek.
    pub missing: String,
}

#[uniffi::export]
pub fn read_font(file: &[u8]) -> Option<FontReport> {
    let face = ttf_parser::Face::parse(file, 0).ok()?;
    let lacks = |c: &char| face.glyph_index(*c).is_none_or(|g| g.0 == 0);
    let greek = ('Α'..='Ω').chain('α'..='ω').filter(|c| c.is_alphabetic());
    let polytonic = ('\u{1f00}'..='\u{1ffc}').filter(|c| c.is_alphabetic());
    let missing: Vec<char> = polytonic.filter(lacks).collect();
    let name = face
        .names()
        .into_iter()
        .filter(|n| matches!(n.name_id, ttf_parser::name_id::FAMILY | ttf_parser::name_id::TYPOGRAPHIC_FAMILY))
        .filter_map(|n| n.to_string())
        .next()
        .unwrap_or_default();
    Some(FontReport {
        name,
        greek: !greek.clone().any(|c| lacks(&c)),
        polytonic: missing.is_empty(),
        latin: !('A'..='Z').chain('a'..='z').any(|c| lacks(&c)),
        missing: missing.into_iter().take(12).collect(),
    })
}
