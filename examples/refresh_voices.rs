use anyhow::{Context, Result};
use ok_converter_common::disc::Disc;
use ok_tekken4_converter::{archive::Archive, fighter_snd};
use serde_json::json;
use std::path::Path;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let disc = Disc::open_path(Path::new(args.first().context("DISC PACK/assets")?))?;
    let root = Path::new(args.get(1).context("PACK/assets")?);
    let mut a = Archive::open(disc.data()?)?;
    let rel = a.release;
    let info = fighter_snd::info(&a.elf, rel);
    let mut fighters = std::fs::read_dir(root.join("t4/fighters"))?
        .map(|e| e.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    fighters.sort();
    for file in fighters.into_iter().filter(|p| p.extension().is_some_and(|s| s == "json")) {
        let mut data: serde_json::Value = serde_json::from_slice(&std::fs::read(&file)?)?;
        let slot = u16::try_from(data.get("slot").and_then(serde_json::Value::as_u64).context("fighter slot")?)?;
        let n = info.voice(usize::from(slot)).context("voice row")?;
        let entry = rel.entry(324 + 6 * slot);
        let bank = a.read(entry)?;
        let mut lines = serde_json::Map::new();
        let mut count = 0;
        for (k, list) in info.lines(n).context("line lists")?.iter().enumerate() {
            let mut files = vec![];
            for &id in list {
                let (off, rate, volume) =
                    info.se(31 + n, id).context("line must resolve inside its own voice descriptor")?;
                let pcm = fighter_snd::clip(&bank, off as usize, None).context("voice sample")?;
                let file = format!("t4/sound/fx/{entry:04}_{off:06x}.flac");
                let dest = root.join(&file);
                std::fs::create_dir_all(dest.parent().context("parent")?)?;
                std::fs::write(
                    dest,
                    ok_converter_common::psx::flac(&ok_converter_common::psx::Pcm { rate, channels: 1, samples: pcm })?,
                )?;
                files.push(json!([file, volume]));
                count += 1;
            }
            lines.insert((k + 2).to_string(), json!(files));
        }
        let object = data.as_object_mut().context("fighter object")?;
        object.insert("lines".into(), lines.into());
        object.insert("random_lines".into(), json!(info.choices(n)));
        std::fs::write(&file, serde_json::to_vec(&data)?)?;
        println!("{}: {count} voice clips", file.display());
    }
    Ok(())
}
