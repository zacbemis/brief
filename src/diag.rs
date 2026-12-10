#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FileId(u32);

impl FileId {
    pub const ROOT: Self = Self(0);

    pub fn new(id: u32) -> Self {
        Self(id)
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self::in_file(FileId::ROOT, start, end)
    }

    pub fn in_file(file: FileId, start: usize, end: usize) -> Self {
        debug_assert!(start <= u32::MAX as usize && end <= u32::MAX as usize);
        Self {
            file,
            start: start as u32,
            end: end as u32,
        }
    }

    pub fn merge(self, other: Span) -> Self {
        debug_assert_eq!(
            self.file, other.file,
            "cannot merge spans from different files"
        );
        Self {
            file: self.file,
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub path: String,
    pub source: String,
}

#[derive(Debug, Clone, Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn new() -> Self {
        Self { files: Vec::new() }
    }

    pub fn add_file(&mut self, path: impl Into<String>, source: impl Into<String>) -> FileId {
        let id = FileId::new(
            u32::try_from(self.files.len()).expect("source map exceeds u32::MAX files"),
        );
        self.files.push(SourceFile {
            path: path.into(),
            source: source.into(),
        });
        id
    }

    pub fn get(&self, id: FileId) -> &SourceFile {
        &self.files[id.index()]
    }

    pub fn files(&self) -> &[SourceFile] {
        &self.files
    }

    pub fn format_error(&self, err: &CompileError) -> String {
        match err.span {
            Some(span) => {
                let file = self.get(span.file);
                err.format_with_source(&file.path, &file.source)
            }
            None => match self.files.first() {
                Some(file) if self.files.len() == 1 => {
                    format!("{}: error: {}", file.path, err.message)
                }
                _ => format!("error: {}", err.message),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub message: String,
    pub span: Option<Span>,
}

impl CompileError {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span: Some(span),
        }
    }

    pub fn without_span(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span: None,
        }
    }

    pub fn format_with_source(&self, path: &str, source: &str) -> String {
        match self.span {
            Some(span) => {
                let (line, col) = byte_offset_to_line_col(source, span.start as usize);
                format!("{path}:{line}:{col}: error: {}", self.message)
            }
            None => format!("{path}: error: {}", self.message),
        }
    }
}

fn byte_offset_to_line_col(source: &str, offset: usize) -> (usize, usize) {
    let mut clamped = offset.min(source.len());
    while clamped > 0 && !source.is_char_boundary(clamped) {
        clamped -= 1;
    }
    let mut line = 1;
    let mut col = 1;
    for ch in source[..clamped].chars() {
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}
