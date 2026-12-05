// SPDX-License-Identifier: GPL-3.0-or-later
//! The mapping file: a saved assignment together with the source colours.
//!
//! The binary layout is documented in `docs/mapping-format.md`.

use std::io::Write;
use std::path::{Path, PathBuf};

use image::RgbImage;

use crate::assign::Assignment;
use crate::prepare::Size;

/// The first 8 bytes of every mapping file.
pub const MAGIC: [u8; 8] = *b"EVRYMAP\0";

/// The format version that this build writes and the highest one it reads.
pub const VERSION: u32 = 1;

const HEADER_LEN: usize = 20;

/// Errors while reading or writing a mapping file.
#[derive(Debug, thiserror::Error)]
pub enum MappingError {
    /// The file could not be read or written.
    #[error("cannot access mapping file '{path}': {source}")]
    Io {
        /// Path of the file.
        path: PathBuf,
        /// Underlying I/O error.
        source: std::io::Error,
    },
    /// The file does not start with the magic value.
    #[error("'{path}' is not an everyone mapping file")]
    NotMapping {
        /// Path of the file.
        path: PathBuf,
    },
    /// The file uses a format version this build cannot read.
    #[error(
        "'{path}' uses mapping format version {found}, but this build supports only version {supported}"
    )]
    UnsupportedVersion {
        /// Path of the file.
        path: PathBuf,
        /// Version in the file.
        found: u32,
        /// Highest supported version.
        supported: u32,
    },
    /// The stored size is outside the allowed output size.
    #[error("'{path}' has an invalid size: {reason}")]
    InvalidSize {
        /// Path of the file.
        path: PathBuf,
        /// Why the size is invalid.
        reason: String,
    },
    /// The file is shorter than its header says.
    #[error("'{path}' is truncated: expected {expected} bytes, found {found}")]
    Truncated {
        /// Path of the file.
        path: PathBuf,
        /// Expected length in bytes.
        expected: usize,
        /// Actual length in bytes.
        found: usize,
    },
    /// The file is longer than its header says.
    #[error("'{path}' has {extra} unexpected bytes after the mapping data")]
    TrailingData {
        /// Path of the file.
        path: PathBuf,
        /// Number of extra bytes.
        extra: usize,
    },
    /// The assignment uses a source pixel twice or not at all.
    #[error("'{path}' is invalid: the assignment is not one-to-one")]
    NotOneToOne {
        /// Path of the file.
        path: PathBuf,
    },
}

/// A saved assignment: output size, source colours and the assignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// Output size.
    pub size: Size,
    /// Prepared source image; pixel `i` is source pixel `i`.
    pub source: RgbImage,
    /// For every output position, the index of the source pixel placed there.
    pub assignment: Assignment,
}

impl Mapping {
    /// Creates a mapping from a prepared source image and its assignment.
    ///
    /// # Panics
    ///
    /// Panics if the assignment length differs from the number of source pixels.
    pub fn new(source: RgbImage, assignment: Assignment) -> Self {
        let size = Size {
            width: source.width(),
            height: source.height(),
        };
        assert_eq!(assignment.0.len(), size.len(), "assignment length");
        Self {
            size,
            source,
            assignment,
        }
    }

    /// The rearranged still image.
    pub fn still_image(&self) -> RgbImage {
        crate::assign::still_image(&self.source, &self.assignment)
    }

    /// Serialises the mapping into the documented binary format.
    pub fn to_bytes(&self) -> Vec<u8> {
        let n = self.size.len();
        let mut out = Vec::with_capacity(HEADER_LEN + 7 * n);
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&self.size.width.to_le_bytes());
        out.extend_from_slice(&self.size.height.to_le_bytes());
        out.extend_from_slice(self.source.as_raw());
        for s in &self.assignment.0 {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    /// Parses a mapping from bytes; `path` is used in error messages.
    pub fn from_bytes(bytes: &[u8], path: &Path) -> Result<Self, MappingError> {
        let path_buf = || path.to_path_buf();
        if bytes.len() < MAGIC.len() || bytes[..MAGIC.len()] != MAGIC {
            return Err(MappingError::NotMapping { path: path_buf() });
        }
        if bytes.len() < HEADER_LEN {
            return Err(MappingError::Truncated {
                path: path_buf(),
                expected: HEADER_LEN,
                found: bytes.len(),
            });
        }
        let word = |offset: usize| {
            u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("4 bytes"))
        };
        let version = word(8);
        if version == 0 || version > VERSION {
            return Err(MappingError::UnsupportedVersion {
                path: path_buf(),
                found: version,
                supported: VERSION,
            });
        }
        let size = Size::new(word(12), word(16)).map_err(|reason| MappingError::InvalidSize {
            path: path_buf(),
            reason,
        })?;
        let n = size.len();
        let expected = HEADER_LEN + 7 * n;
        if bytes.len() < expected {
            return Err(MappingError::Truncated {
                path: path_buf(),
                expected,
                found: bytes.len(),
            });
        }
        if bytes.len() > expected {
            return Err(MappingError::TrailingData {
                path: path_buf(),
                extra: bytes.len() - expected,
            });
        }
        let colors_end = HEADER_LEN + 3 * n;
        let source = RgbImage::from_raw(
            size.width,
            size.height,
            bytes[HEADER_LEN..colors_end].to_vec(),
        )
        .expect("length checked");
        let assignment = Assignment(
            bytes[colors_end..]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c))
                .collect(),
        );
        if !assignment.is_permutation() {
            return Err(MappingError::NotOneToOne { path: path_buf() });
        }
        Ok(Self {
            size,
            source,
            assignment,
        })
    }

    /// Writes the mapping to a file.
    pub fn save(&self, path: &Path) -> Result<(), MappingError> {
        let io = |source| MappingError::Io {
            path: path.to_path_buf(),
            source,
        };
        let mut file = std::io::BufWriter::new(std::fs::File::create(path).map_err(io)?);
        file.write_all(&self.to_bytes()).map_err(io)?;
        file.flush().map_err(io)
    }

    /// Reads a mapping from a file.
    pub fn load(path: &Path) -> Result<Self, MappingError> {
        let bytes = std::fs::read(path).map_err(|source| MappingError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_bytes(&bytes, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn sample() -> Mapping {
        let source = RgbImage::from_fn(6, 4, |x, y| Rgb([x as u8 * 40, y as u8 * 60, 9]));
        let assignment = Assignment((0..24).rev().collect());
        Mapping::new(source, assignment)
    }

    #[test]
    fn round_trip_through_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.evm");
        let mapping = sample();
        mapping.save(&path).unwrap();
        assert_eq!(Mapping::load(&path).unwrap(), mapping);
    }

    #[test]
    fn layout_matches_the_documentation() {
        let bytes = sample().to_bytes();
        assert_eq!(&bytes[0..8], b"EVRYMAP\0");
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 6);
        assert_eq!(u32::from_le_bytes(bytes[16..20].try_into().unwrap()), 4);
        // Source pixel (1, 0) is the second RGB triple.
        assert_eq!(&bytes[23..26], &[40, 0, 9]);
        // Output position 0 holds source index 23.
        let first = 20 + 3 * 24;
        assert_eq!(
            u32::from_le_bytes(bytes[first..first + 4].try_into().unwrap()),
            23
        );
        assert_eq!(bytes.len(), 20 + 7 * 24);
    }

    #[test]
    fn rejects_files_that_are_not_mappings() {
        let err = Mapping::from_bytes(b"\x89PNG\r\n\x1a\nrest", Path::new("x.png")).unwrap_err();
        assert!(matches!(err, MappingError::NotMapping { .. }));
        assert!(err.to_string().contains("not an everyone mapping file"));
    }

    #[test]
    fn rejects_truncated_and_padded_files() {
        let bytes = sample().to_bytes();
        let err = Mapping::from_bytes(&bytes[..bytes.len() - 100], Path::new("m")).unwrap_err();
        assert!(err.to_string().contains("truncated"), "{err}");
        let mut long = bytes.clone();
        long.push(0);
        assert!(matches!(
            Mapping::from_bytes(&long, Path::new("m")),
            Err(MappingError::TrailingData { extra: 1, .. })
        ));
    }

    #[test]
    fn rejects_duplicate_source_indices() {
        let mut bytes = sample().to_bytes();
        let first = 20 + 3 * 24;
        let second = bytes[first + 4..first + 8].to_vec();
        bytes[first..first + 4].copy_from_slice(&second);
        let err = Mapping::from_bytes(&bytes, Path::new("m")).unwrap_err();
        assert!(err.to_string().contains("not one-to-one"), "{err}");
    }

    #[test]
    fn rejects_newer_versions() {
        let mut bytes = sample().to_bytes();
        bytes[8..12].copy_from_slice(&7u32.to_le_bytes());
        let err = Mapping::from_bytes(&bytes, Path::new("m")).unwrap_err();
        let text = err.to_string();
        assert!(text.contains('7') && text.contains('1'), "{text}");
    }

    #[test]
    fn rejects_invalid_sizes() {
        let mut bytes = sample().to_bytes();
        bytes[12..16].copy_from_slice(&1u32.to_le_bytes());
        assert!(matches!(
            Mapping::from_bytes(&bytes, Path::new("m")),
            Err(MappingError::InvalidSize { .. })
        ));
    }
}
