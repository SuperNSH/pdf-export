use std::{collections::HashMap, sync::Arc};

use read_fonts::{FontRef, types::Tag};
use unicode_script::Script;

use crate::error::{ErrorKind, PdfExportError};

pub(crate) type Bytes = Arc<dyn AsRef<[u8]> + Send + Sync>;

pub(crate) struct Face {
    pub(crate) shaper: harfrust::Font,
    pub(crate) draw: krilla::text::Font,
    pub(crate) units_per_em: f32,
}

impl Face {
    fn open(bytes: Bytes, index: u32) -> Option<Self> {
        let parsed = FontRef::from_index((*bytes).as_ref(), index).ok()?;
        let drawable = [b"glyf", b"CFF ", b"CFF2", b"sbix", b"CBDT", b"SVG "]
            .into_iter()
            .any(|tag| parsed.table_data(Tag::new(tag)).is_some());
        if !drawable {
            return None;
        }
        let shaper = harfrust::Font::new(harfrust::font::Blob::from(bytes.clone()), index)?;
        let draw = krilla::text::Font::new(krilla::Data::from(bytes), index)?;
        let units_per_em = f32::from(shaper.units_per_em());
        Some(Self {
            shaper,
            draw,
            units_per_em,
        })
    }

    pub(crate) fn covers(&self, cluster: &str) -> bool {
        let charmap = self.shaper.charmap();
        cluster.chars().filter(|c| needs_glyph(*c)).all(|c| {
            charmap
                .map_unicode(c)
                .is_some_and(|glyph| glyph.to_u32() != 0)
        })
    }
}

pub(crate) fn needs_glyph(c: char) -> bool {
    !(c.is_whitespace() || is_default_ignorable(c))
}

fn is_default_ignorable(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E0FFF}'
    )
}

pub(crate) struct Fonts {
    faces: Vec<Face>,
    preferred: HashMap<(Script, Option<&'static str>), Vec<usize>>,
    missing: std::collections::HashSet<String>,
    #[cfg(not(target_arch = "wasm32"))]
    system: Option<system::System>,
}

impl Fonts {
    pub(crate) fn new(primary: &[u8]) -> Result<Self, PdfExportError> {
        let face = Face::open(Arc::new(primary.to_vec()), 0)
            .ok_or_else(|| PdfExportError::new(ErrorKind::FontInvalid))?;
        Ok(Self {
            faces: vec![face],
            preferred: HashMap::new(),
            missing: std::collections::HashSet::new(),
            #[cfg(not(target_arch = "wasm32"))]
            system: None,
        })
    }

    pub(crate) fn face(&self, index: usize) -> &Face {
        &self.faces[index]
    }

    pub(crate) fn face_for(
        &mut self,
        cluster: &str,
        script: Script,
        language: Option<&'static str>,
    ) -> Result<usize, PdfExportError> {
        if self.faces[0].covers(cluster) {
            return Ok(0);
        }
        let key = (script, language);
        if let Some(found) = self.preferred.get(&key).and_then(|list| {
            list.iter()
                .find(|index| self.faces[**index].covers(cluster))
        }) {
            return Ok(*found);
        }
        if !self.missing.contains(cluster) {
            if let Some(found) = self.search(cluster, script, language) {
                self.preferred.entry(key).or_default().push(found);
                return Ok(found);
            }
            self.missing.insert(cluster.to_owned());
        }
        Err(PdfExportError::new(ErrorKind::GlyphMissing))
    }

    #[cfg(target_arch = "wasm32")]
    fn search(
        &mut self,
        _cluster: &str,
        _script: Script,
        _language: Option<&'static str>,
    ) -> Option<usize> {
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn search(
        &mut self,
        cluster: &str,
        script: Script,
        language: Option<&'static str>,
    ) -> Option<usize> {
        let system = self.system.get_or_insert_with(system::System::new);
        system.find(&mut self.faces, cluster, script, language)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod system {
    use std::{collections::HashMap, sync::Arc};

    use fontique::{
        Collection, CollectionOptions, FallbackKey, FamilyId, GenericFamily, Language, QueryFamily,
        QueryFont, QueryStatus, SourceCache,
    };
    use unicode_script::Script;

    use super::Face;

    const GENERIC: [GenericFamily; 6] = [
        GenericFamily::SansSerif,
        GenericFamily::Emoji,
        GenericFamily::Serif,
        GenericFamily::Math,
        GenericFamily::SystemUi,
        GenericFamily::Monospace,
    ];

    const PLACEHOLDER_FAMILIES: [&str; 3] = [".LastResort", "LastResort", "Last Resort"];

    pub(super) struct System {
        collection: Collection,
        cache: SourceCache,
        opened: HashMap<(u64, u32), usize>,
        placeholders: Vec<FamilyId>,
    }

    impl System {
        pub(super) fn new() -> Self {
            let mut collection = Collection::new(CollectionOptions {
                shared: false,
                system_fonts: true,
            });
            let placeholders = PLACEHOLDER_FAMILIES
                .iter()
                .filter_map(|name| collection.family_id(name))
                .collect();
            Self {
                collection,
                cache: SourceCache::default(),
                opened: HashMap::new(),
                placeholders,
            }
        }

        pub(super) fn find(
            &mut self,
            faces: &mut Vec<Face>,
            cluster: &str,
            script: Script,
            language: Option<&'static str>,
        ) -> Option<usize> {
            let tag: [u8; 4] = script.short_name().as_bytes().try_into().ok()?;
            let language = language.and_then(|tag| Language::parse(tag).ok());
            let fallback = FallbackKey::new(fontique::Script::from_bytes(tag), language.as_ref());
            self.query(faces, cluster, fallback, &[])
                .or_else(|| {
                    let generic: Vec<QueryFamily<'_>> =
                        GENERIC.into_iter().map(QueryFamily::Generic).collect();
                    self.query(faces, cluster, fallback, &generic)
                })
                .or_else(|| {
                    let names: Vec<String> =
                        self.collection.family_names().map(str::to_owned).collect();
                    let every: Vec<QueryFamily<'_>> =
                        names.iter().map(|name| QueryFamily::Named(name)).collect();
                    self.query(faces, cluster, fallback, &every)
                })
        }

        fn query(
            &mut self,
            faces: &mut Vec<Face>,
            cluster: &str,
            fallback: FallbackKey,
            families: &[QueryFamily<'_>],
        ) -> Option<usize> {
            let mut query = self.collection.query(&mut self.cache);
            query.set_families(families.iter().cloned());
            if families.is_empty() {
                query.set_fallbacks(fallback);
            }
            let opened = &mut self.opened;
            let placeholders = &self.placeholders;
            let mut found = None;
            query.matches_with(|font: &QueryFont| {
                if placeholders.contains(&font.family.0) || !maps(font, cluster) {
                    return QueryStatus::Continue;
                }
                let key = (font.blob.id(), font.index);
                if let Some(index) = opened.get(&key) {
                    found = Some(*index);
                    return QueryStatus::Stop;
                }
                match Face::open(Arc::new(font.blob.clone()), font.index) {
                    Some(face) if face.covers(cluster) => {
                        found = Some(faces.len());
                        opened.insert(key, faces.len());
                        faces.push(face);
                        QueryStatus::Stop
                    }
                    _ => QueryStatus::Continue,
                }
            });
            found
        }
    }

    fn maps(font: &QueryFont, cluster: &str) -> bool {
        font.charmap().is_some_and(|charmap| {
            cluster
                .chars()
                .filter(|c| super::needs_glyph(*c))
                .all(|c| charmap.map(c).is_some_and(|glyph| glyph != 0))
        })
    }
}
