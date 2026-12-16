#![forbid(unsafe_code)]
#![deny(clippy::all)]

use std::env;
use wasm_bindgen_cli_support::Bindgen;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let wasm = args.next().ok_or("Expected path to compiled .wasm file")?;
    let output = args
        .next()
        .ok_or("Expected output directory for generated JS bindings")?;
    let out_name = match args.next() {
        Some(arg) => {
            let text = arg
                .into_string()
                .map_err(|_| "Expected UTF-8 output base name")?;
            if text.is_empty() {
                "nmr_wasm".to_owned()
            } else {
                text
            }
        }
        None => "nmr_wasm".to_owned(),
    };

    Bindgen::new()
        .input_path(wasm)
        .out_name(&out_name)
        .remove_name_section(true)
        .remove_producers_section(true)
        .web(true)?
        .generate(output)?;
    Ok(())
}
