// Copyright (c) 2026 DraftCraft Engineering Ventures {D.E.V.} and contributors.
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The NC1 importer: opens a DSTV NC file (`.nc`, `.nc1`) as a new design holding the plate it
//! describes, as an ordinary sketch and extrude, with a report of what the design does not say
//! the way the file did.
//!
//! The reader (`nc1`) is shared with the exporter plugin; `plate` turns a part into the design.

// Never crash on a hostile file: no panicking calls outside tests.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

// The WIT is a copy of the host's, put in `wit/` by the build (see ../README.md).
#[cfg(target_arch = "wasm32")]
mod guest {
    wit_bindgen::generate!({ path: "wit", world: "importer-plugin" });

    use craft::plugin::types::{FieldFailure, PluginError};
    use craft::plugin::{design, source};
    use exports::craft::plugin::importer::Guest;

    use crate::{Options, convert};

    struct Importer;

    impl Guest for Importer {
        fn import_file(_entry: String, file: source::FileInfo, options: String) -> Result<String, PluginError> {
            let options = Options::parse(&options).map_err(|e| invalid("options", e))?;
            if file.size > crate::nc1::MAX_NC1_BYTES as u64 {
                return Err(invalid("file", "the file is larger than 64 MiB"));
            }
            // The path "" is the file being opened.
            let mut bytes = Vec::new();
            while (bytes.len() as u64) < file.size {
                let chunk = source::read("", bytes.len() as u64, 1 << 20)?;
                if chunk.is_empty() {
                    break;
                }
                bytes.extend_from_slice(&chunk);
            }
            let done = convert(&bytes, &file.name, &options).map_err(|e| invalid("file", e))?;
            for chunk in done.design.as_bytes().chunks(1 << 20) {
                design::write(chunk)?;
            }
            Ok(done.report)
        }
    }

    fn invalid(field: &str, reason: impl ToString) -> PluginError {
        PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.to_string() })
    }

    export!(Importer);
}

#[path = "../../shared/nc1.rs"]
pub mod nc1;
pub mod plate;

/// What the user can set when opening a file.
#[derive(Default, Debug)]
pub struct Options {
    /// The plate's thickness in mm, instead of the header's.
    pub thickness: Option<f64>,
}

impl Options {
    /// Reads the options the host passes as JSON text (empty or `null` means the defaults).
    pub fn parse(text: &str) -> Result<Options, String> {
        if text.trim().is_empty() {
            return Ok(Options::default());
        }
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let thickness = match value.get("thickness") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => Some(
                v.as_f64()
                    .filter(|t| t.is_finite() && *t > 0.0 && *t <= plate::MAX_THICKNESS)
                    .ok_or("thickness must be a number of mm, more than 0 and at most 500")?,
            ),
        };
        Ok(Options { thickness })
    }
}

/// A finished import: the design file's text and the loss report's.
pub struct Converted {
    pub design: String,
    pub report: String,
}

/// Turns the bytes of an NC1 file into a design and its report. `file_name` names the design when
/// the file has no piece mark.
pub fn convert(bytes: &[u8], file_name: &str, options: &Options) -> Result<Converted, String> {
    let part = nc1::read_nc1_bytes(bytes)?;
    let plate = plate::Plate::new(&part, options.thickness)?;
    let stem = std::path::Path::new(file_name).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let name = [part.header.piece.trim(), stem.trim()].into_iter().find(|n| !n.is_empty()).unwrap_or("Plate").chars().take(200).collect::<String>();
    Ok(Converted { design: plate.design(&part, &name).to_string(), report: plate::report(&plate, &part).to_string() })
}

#[cfg(test)]
mod tests;
