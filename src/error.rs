use std::fmt;
use std::path::PathBuf;

/// Everything that can go wrong in Spotrust, with a message fit for the terminal.
#[derive(Debug)]
pub enum SpotrustError {
    NotFound(String),
    Io {
        path: Option<PathBuf>,
        source: std::io::Error,
    },
    Zip(String),
    Pool(String),
    Dll(String),
    InvalidRegex(String),
    PatternNotFound(String),
    NotPatched(String),
    Verification(String),
    Usage(String),
}

impl SpotrustError {
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        SpotrustError::Io {
            path: Some(path.into()),
            source,
        }
    }

    pub fn with_path(self, path: impl Into<PathBuf>) -> Self {
        if let SpotrustError::Io {
            path: mut p,
            source,
        } = self
        {
            if p.is_none() {
                p = Some(path.into());
            }
            return SpotrustError::Io { path: p, source };
        }
        self
    }
}

impl fmt::Display for SpotrustError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SpotrustError::NotFound(msg) => write!(f, "{msg}"),
            SpotrustError::Io { path, source } => match path {
                Some(p) => write!(f, "I/O error on {}: {source}", p.display()),
                None => write!(f, "I/O error: {source}"),
            },
            SpotrustError::Zip(msg) => write!(f, "xpui.spa error: {msg}"),
            SpotrustError::Pool(msg) => write!(f, "xpui.js error: {msg}"),
            SpotrustError::Dll(msg) => write!(f, "Spotify.dll error: {msg}"),
            SpotrustError::InvalidRegex(msg) => write!(f, "invalid regex: {msg}"),
            SpotrustError::PatternNotFound(msg) => write!(f, "pattern not found: {msg}"),
            SpotrustError::NotPatched(msg) => write!(f, "{msg}"),
            SpotrustError::Verification(msg) => write!(f, "verification failed: {msg}"),
            SpotrustError::Usage(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for SpotrustError {}

impl From<zip::result::ZipError> for SpotrustError {
    fn from(e: zip::result::ZipError) -> Self {
        SpotrustError::Zip(e.to_string())
    }
}

impl From<std::io::Error> for SpotrustError {
    fn from(e: std::io::Error) -> Self {
        SpotrustError::Io {
            path: None,
            source: e,
        }
    }
}

pub type Result<T> = std::result::Result<T, SpotrustError>;
