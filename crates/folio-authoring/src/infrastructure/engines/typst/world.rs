use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use folio_kernel::{CoreError, DocumentSnapshot, WorkspaceFileResolver};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, FontInfo};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

enum FontSlotSource {
    Embedded(Font),
    File {
        path: PathBuf,
        index: u32,
    },
    Binary {
        data: Arc<dyn AsRef<[u8]> + Send + Sync>,
        index: u32,
    },
}

struct FontSlot {
    source: FontSlotSource,
    loaded: OnceLock<Option<Font>>,
}

impl FontSlot {
    fn from_embedded(font: Font) -> Self {
        let cell = OnceLock::new();
        let _ = cell.set(Some(font.clone()));
        Self {
            source: FontSlotSource::Embedded(font),
            loaded: cell,
        }
    }

    fn from_file(path: PathBuf, index: u32) -> Self {
        Self {
            source: FontSlotSource::File { path, index },
            loaded: OnceLock::new(),
        }
    }

    fn from_binary(data: Arc<dyn AsRef<[u8]> + Send + Sync>, index: u32) -> Self {
        Self {
            source: FontSlotSource::Binary { data, index },
            loaded: OnceLock::new(),
        }
    }

    fn get(&self) -> Option<Font> {
        self.loaded
            .get_or_init(|| match &self.source {
                FontSlotSource::Embedded(font) => Some(font.clone()),
                FontSlotSource::File { path, index } => {
                    let raw = std::fs::read(path).ok()?;
                    Font::new(Bytes::new(raw), *index)
                }
                FontSlotSource::Binary { data, index } => {
                    Font::new(Bytes::new(data.as_ref().as_ref().to_vec()), *index)
                }
            })
            .clone()
    }
}

struct SharedFonts {
    book: LazyHash<FontBook>,
    slots: Vec<FontSlot>,
    families: Vec<String>,
}

fn shared_fonts() -> &'static SharedFonts {
    static FONTS: OnceLock<SharedFonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut book = FontBook::new();
        let mut slots = Vec::new();
        let mut family_names = BTreeSet::new();

        for data in typst_assets::fonts() {
            let bytes = Bytes::new(data);
            for font in Font::iter(bytes) {
                let info = font.info().clone();
                family_names.insert(info.family.clone());
                book.push(info);
                slots.push(FontSlot::from_embedded(font));
            }
        }

        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        // Temporary per-file buffer cache during scan so TTC collections are read once, then dropped.
        let mut temp_file_cache: HashMap<PathBuf, Vec<u8>> = HashMap::new();
        for face in db.faces() {
            match &face.source {
                fontdb::Source::Binary(shared) => {
                    let bytes = shared.as_ref().as_ref();
                    if let Some(info) = FontInfo::new(bytes, face.index) {
                        family_names.insert(info.family.clone());
                        book.push(info);
                        slots.push(FontSlot::from_binary(Arc::clone(shared), face.index));
                    }
                }
                fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => {
                    if !temp_file_cache.contains_key(path) {
                        let Ok(raw) = std::fs::read(path) else {
                            continue;
                        };
                        temp_file_cache.insert(path.clone(), raw);
                    }
                    if let Some(raw) = temp_file_cache.get(path)
                        && let Some(info) = FontInfo::new(raw, face.index)
                    {
                        family_names.insert(info.family.clone());
                        book.push(info);
                        slots.push(FontSlot::from_file(path.clone(), face.index));
                    }
                }
            }
            if temp_file_cache.len() > 64 {
                temp_file_cache.clear();
            }
        }

        SharedFonts {
            book: LazyHash::new(book),
            slots,
            families: family_names.into_iter().collect(),
        }
    })
}

/// Returns all unique font family names available to Typst (embedded + system fonts).
#[must_use]
pub fn available_font_families() -> &'static [String] {
    &shared_fonts().families
}

fn shared_library() -> &'static LazyHash<Library> {
    static LIBRARY: OnceLock<LazyHash<Library>> = OnceLock::new();
    LIBRARY.get_or_init(|| LazyHash::new(Library::default()))
}

/// Bridges a [`DocumentSnapshot`] and [`WorkspaceFileResolver`] into Typst's [`World`] trait.
pub struct FolioTypstWorld<'a> {
    main_id: FileId,
    main_source: Source,
    resolver: &'a dyn WorkspaceFileResolver,
    source_cache: Mutex<HashMap<FileId, Source>>,
    file_cache: Mutex<HashMap<FileId, Bytes>>,
}

impl<'a> FolioTypstWorld<'a> {
    /// Creates a new Typst world rooted at the given document snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError::EngineFailure`] if the document path cannot be represented
    /// as a valid Typst virtual path.
    pub fn new(
        document: &DocumentSnapshot,
        resolver: &'a dyn WorkspaceFileResolver,
    ) -> Result<Self, CoreError> {
        let normalized = document.path().to_string_lossy().replace('\\', "/");
        let vpath = VirtualPath::new(normalized.trim_start_matches('/')).map_err(|err| {
            CoreError::EngineFailure {
                engine: "typst".to_owned(),
                reason: format!("invalid virtual path: {err:?}"),
            }
        })?;
        let main_id = FileId::new(RootedPath::new(VirtualRoot::Project, vpath));
        let main_source = Source::new(main_id, document.text().to_owned());

        Ok(Self {
            main_id,
            main_source,
            resolver,
            source_cache: Mutex::new(HashMap::new()),
            file_cache: Mutex::new(HashMap::new()),
        })
    }

    fn read_file_bytes(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main_id {
            return Ok(Bytes::from_string(self.main_source.text().to_owned()));
        }

        if let Ok(cache) = self.file_cache.lock()
            && let Some(cached) = cache.get(&id)
        {
            return Ok(cached.clone());
        }

        let path = file_id_to_path(id);
        let raw = self
            .resolver
            .read_bytes(&path)
            .map_err(|_| FileError::NotFound(path))?;
        let bytes = Bytes::new(raw);

        if let Ok(mut cache) = self.file_cache.lock() {
            cache.insert(id, bytes.clone());
        }

        Ok(bytes)
    }
}

impl World for FolioTypstWorld<'_> {
    fn library(&self) -> &LazyHash<Library> {
        shared_library()
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &shared_fonts().book
    }

    fn main(&self) -> FileId {
        self.main_id
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main_id {
            return Ok(self.main_source.clone());
        }

        if let Ok(cache) = self.source_cache.lock()
            && let Some(cached) = cache.get(&id)
        {
            return Ok(cached.clone());
        }

        let bytes = self.read_file_bytes(id)?;
        let text = std::str::from_utf8(bytes.as_slice()).map_err(|_| FileError::InvalidUtf8)?;
        let source = Source::new(id, text.to_owned());

        if let Ok(mut cache) = self.source_cache.lock() {
            cache.insert(id, source.clone());
        }

        Ok(source)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.read_file_bytes(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        shared_fonts().slots.get(index).and_then(FontSlot::get)
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

fn file_id_to_path(id: FileId) -> PathBuf {
    let raw = id.vpath().get_with_slash();
    PathBuf::from(raw.trim_start_matches('/'))
}
