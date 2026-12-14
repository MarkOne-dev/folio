use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use folio_core::{CoreError, DocumentSnapshot, WorkspaceFileResolver};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

struct SharedFonts {
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

fn shared_fonts() -> &'static SharedFonts {
    static FONTS: OnceLock<SharedFonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut book = FontBook::new();
        let mut fonts = Vec::new();
        for data in typst_assets::fonts() {
            let bytes = Bytes::new(data);
            for font in Font::iter(bytes) {
                book.push(font.info().clone());
                fonts.push(font);
            }
        }
        SharedFonts {
            book: LazyHash::new(book),
            fonts,
        }
    })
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
        shared_fonts().fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        None
    }
}

fn file_id_to_path(id: FileId) -> PathBuf {
    let raw = id.vpath().get_with_slash();
    PathBuf::from(raw.trim_start_matches('/'))
}
