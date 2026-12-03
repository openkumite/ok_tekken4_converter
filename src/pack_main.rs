//! `t4_convert pack DISC PACK [--skip=music]`: the pack (pack.rs) of the disc image DISC (.iso, or one in an archive)
//! into the folder PACK (emptied first), without the parts `--skip` names. `t4_convert list DISC`: its DATA.BIN.

use anyhow::{Result, bail};
use ok_converter_common::disc::Disc;
use ok_converter_common::io::{Ctx, StdFs, print_line};
use ok_tekken4_converter::{archive::Archive, pack};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let r = match args.first().map(String::as_str) {
        Some("pack") => pack_main(args.get(1..).unwrap_or_default()),
        Some("list") => list_main(args.get(1..).unwrap_or_default()),
        _ => Err(anyhow::anyhow!("usage: t4_convert pack DISC PACK [--skip=music]\n       t4_convert list DISC")),
    };
    if let Err(e) = r {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

/// `pack DISC PACK [--skip=music]`
fn pack_main(args: &[String]) -> Result<()> {
    let (paths, skip): (Vec<&String>, Vec<&String>) = args.iter().partition(|a| !a.starts_with("--"));
    let [disc, out] = paths[..] else { bail!("usage: t4_convert pack DISC PACK [--skip=music]") };
    let skip: Vec<&str> = skip.iter().filter_map(|a| a.strip_prefix("--skip=")).flat_map(|s| s.split(',')).collect();
    if let Some(s) = skip.iter().find(|s| !pack::OPTIONAL.iter().any(|o| o.0 == **s)) {
        bail!("--skip={s}: the parts a conversion can leave out are {:?}", pack::OPTIONAL.map(|o| o.0));
    }
    let disc = Disc::open_path(Path::new(disc))?;
    pack::convert(&Ctx { out: &StdFs(out.into()), log: &print_line, jobs: 1 }, disc.data()?, &skip)?;
    Ok(())
}

/// `list DISC`: the release, then each file of DATA.BIN: its number, first sector and size.
fn list_main(args: &[String]) -> Result<()> {
    let [disc] = args else { bail!("usage: t4_convert list DISC") };
    let disc = Disc::open_path(Path::new(disc))?;
    let a = Archive::open(disc.data()?)?;
    print_line(&format!("{:?}, {} slots", a.release, a.index.slots));
    for e in &a.index.entries {
        print_line(&format!("{:4}  sector {:>7}  {:>9} bytes", e.id, e.sector, e.size));
    }
    Ok(())
}
