use anyhow::{Context, Result};
use ok_converter_common::disc::Disc;
use ok_tekken4_converter::{archive::Archive, face};
use std::path::Path;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let disc = Disc::open_path(Path::new(args.first().context("DISC PACK/assets")?))?;
    let mut archive = Archive::open(disc.data()?)?;
    face::refresh(&mut archive, Path::new(args.get(1).context("PACK/assets")?))
}
