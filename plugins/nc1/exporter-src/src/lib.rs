// Copyright (c) 2026 DraftCraft Engineering Ventures {D.E.V.} and contributors.
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The NC1 exporter: writes the open design as a DSTV NC file, when the design is a steel plate
//! the way the importer makes it (a sketch of the outline, its cut-outs and round holes, and an
//! extrude of the outline's region). A design that is anything else is refused with the reason,
//! never written wrong.
//!
//! The design is read through three read-only commands the manifest lists; `part` turns their
//! replies into the part, and `nc1` (shared with the importer) writes it.

// Never crash on a hostile file: no panicking calls outside tests.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

#[cfg(target_arch = "wasm32")]
mod guest {
    wit_bindgen::generate!({ path: "wit", world: "exporter-plugin" });

    use craft::plugin::commands;
    use craft::plugin::types::{FieldFailure, PluginError};
    use exports::craft::plugin::formats_provider::Guest;
    use serde_json::{Value, json};

    struct Exporter;

    impl Guest for Exporter {
        fn export_file(_slot: String, _options: String) -> Result<Vec<u8>, PluginError> {
            let run = |command: &str, args: Value| -> Result<Value, PluginError> {
                let reply = commands::run(command, &args.to_string())?;
                serde_json::from_str(&reply).map_err(|e| invalid("design", format!("{command} gave an unreadable reply: {e}")))
            };
            let inspect = run("document.inspect", json!({}))?;
            let sketch = crate::part::first_sketch(&inspect).ok_or_else(|| invalid("design", "the design has no sketch to write a plate from"))?;
            let sketch = run("sketch.inspect", json!({"sketch": sketch}))?;
            let measure = run("inspect.measure", json!({}))?;
            let part = crate::part::build(&inspect, &sketch, &measure).map_err(|e| invalid("design", e))?;
            Ok(crate::nc1::write_nc1(&part).into_bytes())
        }
    }

    fn invalid(field: &str, reason: impl ToString) -> PluginError {
        PluginError::InvalidInput(FieldFailure { field: field.into(), reason: reason.to_string() })
    }

    export!(Exporter);
}

#[path = "../../shared/nc1.rs"]
pub mod nc1;
pub mod part;

#[cfg(test)]
mod tests;
