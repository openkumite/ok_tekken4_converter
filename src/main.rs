#![allow(clippy::all, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
//! t4conv: Tekken 4 (PS2, NTSC-U SLUS_203.28) asset converter.
//!
//! Phase 1: DATA.BIN index, FMV video -> MP4/WebM, PS-ADPCM audio -> WAV/OGG,
//! raw dump of not-yet-identified entries, static three.js gallery.
//! (Its modules are as the user wrote them: rustfmt skips them.)
#[rustfmt::skip]
mod gallery;
#[rustfmt::skip]
mod iso;
#[rustfmt::skip]
mod video;
use ok_tekken4_converter::select;
#[rustfmt::skip]
mod menu;
#[rustfmt::skip]
mod movies;
#[rustfmt::skip]
mod vs_screen;
#[rustfmt::skip]
mod theater;
#[rustfmt::skip]
mod story;
use ok_tekken4_converter::fight_ui;
use ok_tekken4_converter::fighter_snd;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use classify::Kind;
use ok_tekken4_converter::{
    adpcm, arena, bgm, chr, classify, cloth, container, export_chr, export_motion, flyby, gs, index, materials, motion,
    movelist, stage, stage_light, stage_obj, stage_snd, tim2,
};
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Parser)]
#[command(version, about = "Tekken 4 PS2 ISO asset converter")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show the DATA.BIN index and a per-type summary.
    Info { iso: PathBuf },
    /// Convert assets and generate the web gallery.
    Convert {
        iso: PathBuf,
        #[arg(short, long, default_value = "out")]
        out: PathBuf,
        /// Comma-separated stages: video,audio,raw,textures,models,stages,motions
        #[arg(long, default_value = "video,audio,raw,textures,models,stages,motions,select,menu,objects")]
        only: String,
        /// Skip WebM (VP9 encoding is slow); MP4 is always produced.
        #[arg(long)]
        no_webm: bool,
        /// Sample rate to assume for ADPCM audio (headerless; see README).
        #[arg(long)]
        rate: Option<u32>,
        /// Parallel worker threads (default: all cores).
        #[arg(short, long)]
        jobs: Option<usize>,
    },
    /// Serve the gallery at http://127.0.0.1:PORT
    Serve {
        #[arg(default_value = "out")]
        dir: PathBuf,
        #[arg(short, long, default_value_t = 8080)]
        port: u16,
    },
}

struct Source {
    stage_names: Vec<String>,
    songs: Vec<bgm::Song>,
    character_names: Vec<String>,
    character_slots: Vec<(i32, u16)>,
    character_ids: Vec<i32>,
    select: select::Info,
    stage_snd: stage_snd::Info,
    fighter_snd: fighter_snd::Info,
    fight_ui: serde_json::Value,
    shadow_alpha: Vec<Option<f32>>,
    shore: Vec<Option<serde_json::Value>>,
    movies: Vec<movies::Movie>,
    vs: serde_json::Value,
    theater: serde_json::Value,
    story: serde_json::Value,
    font6: Option<(u32, u32, Vec<u8>, serde_json::Value)>,
    font7: Option<(u32, u32, Vec<u8>, serde_json::Value)>,
    iso: PathBuf,
    data_lba: u32,
    data_size: u64,
    index: index::Index,
    release: index::Release,
}

fn open_source(path: &Path) -> Result<Source> {
    let mut iso = iso::Iso::open(path)?;
    let data = iso.find("TEKKEN/DATA.BIN")?;
    let cnf_entry = iso.find("SYSTEM.CNF")?;
    let cnf = String::from_utf8_lossy(&iso.read_file(&cnf_entry)?).to_string();
    let boot = cnf
        .lines()
        .find_map(|l| l.split_once("cdrom0:\\").map(|(_, r)| r.split(';').next().unwrap_or("").to_string()))
        .context("BOOT2 not found in SYSTEM.CNF")?;
    let elf_entry = iso.find(&boot)?;
    let elf = iso.read_file(&elf_entry)?;
    let index = index::locate(&elf, data.size as u64)?;
    let release = index::Release::of(&boot);
    let stage_names = index::stage_names(&elf);
    let songs = bgm::songs(&elf, &stage_names, release);
    let character_names = index::character_names(&elf);
    let character_slots = index::character_slots(&elf);
    let character_ids = index::character_ids(&elf);
    let select = select::info(&elf);
    let stage_snd = stage_snd::info(&elf, release);
    let fighter_snd = fighter_snd::info(&elf, release);
    let font6 = menu::font6(&elf);
    let font7 = menu::font7(&elf);
    let fight_ui = fight_ui::tables(&elf, release, &character_slots);
    let shadow_alpha = (0..17).map(|v| stage_light::darkness(&elf, v, release)).collect();
    let shore = (0..17).map(|v| stage_light::water_fade(&elf, v, release)).collect();
    let movies = movies::tables(&elf);
    let vs = vs_screen::tables(&elf);
    let theater = theater::tables(&elf);
    let story = story::tables(&elf);
    Ok(Source {
        stage_names,
        songs,
        character_names,
        character_slots,
        character_ids,
        select,
        stage_snd,
        fighter_snd,
        fight_ui,
        shadow_alpha,
        shore,
        movies,
        vs,
        theater,
        story,
        font6,
        font7,
        iso: path.to_path_buf(),
        data_lba: data.lba,
        data_size: data.size as u64,
        index,
        release,
    })
}

#[derive(Serialize)]
struct Item {
    #[serde(flatten)]
    entry: index::Entry,
    kind: Kind,
    files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layout: Option<adpcm::Layout>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rate: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration: Option<f64>,
    head: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    images: Vec<ImageOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sections: Option<Vec<container::Section>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    models: Vec<ModelOut>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    stages: Vec<StageOut>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    clips: Vec<ClipOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    motion_bank: Option<String>,
    /// fighter intro / win-pose cameras (section 4 of a fighter's bank container, flyby.rs decode_bank)
    #[serde(skip_serializing_if = "Option::is_none")]
    cameras: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    moves: Option<MovesOut>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    keyed: bool,
}

static BANKS: std::sync::Mutex<Vec<(u64, u16, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());
static REF_SKELETON: std::sync::Mutex<Option<Vec<chr::Bone>>> = std::sync::Mutex::new(None);

fn fnv(d: &[u8]) -> u64 {
    d.iter().fold(0xcbf29ce484222325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// A fighter's move list: own-bank and common-bank (entry 19) motion slots its moves use.
#[derive(Serialize, Clone)]
struct MovesOut {
    own: Vec<u16>,
    common: Vec<u16>,
    hands: std::collections::BTreeMap<String, Vec<movelist::HandEvent>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rounds: Option<serde_json::Value>,
    /// the character's voice lines (EE voice bank files by nibble 2..4), for lines the opponent triggers
    #[serde(skip_serializing_if = "Option::is_none")]
    lines: Option<serde_json::Value>,
}

#[derive(Serialize)]
struct BankOut {
    name: String,
    first_entry: u16,
    motions: usize,
    frames: usize,
}

#[derive(Serialize)]
struct ClipOut {
    file: String,
    offset: usize,
    duration: f64,
    /// music: song name, game song index and loop start (seconds)
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    song: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    loop_start: Option<f64>,
    /// end of the loop body (seconds); the song's ending segment follows it in the file (played after a KO)
    #[serde(skip_serializing_if = "Option::is_none")]
    loop_end: Option<f64>,
}

#[derive(Serialize)]
struct StageOut {
    file: String,
    section: usize,
    batches: usize,
    vertices: usize,
    triangles: usize,
    materials: usize,
    unresolved_batches: usize,
    /// Triangles skipped because an earlier pass already drew the same triangle.
    overlay_dropped: usize,
    /// Stage name from the game's stage table (slot = stage index).
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// Fight-start camera (metres): eye and look-at target, plus where it came from.
    camera: arena::StageCamera,
}

#[derive(Serialize)]
struct ModelOut {
    file: String,
    section: usize,
    bones: usize,
    vertices: usize,
    triangles: usize,
    materials: usize,
    unresolved_batches: usize,
    /// Fingerprint of the mesh section: models sharing it differ only in textures (colour variants).
    mesh: String,
    /// Fingerprint of the skeleton proportions: models sharing it are the same character.
    skeleton: String,
    /// Character id = lowest entry id with this skeleton; name if confirmed.
    #[serde(skip_serializing_if = "Option::is_none")]
    character: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    character_name: Option<String>,
    /// The game's character slot (model entries 322 + 6s, 323 + 6s), its roster index and costume.
    #[serde(skip_serializing_if = "Option::is_none")]
    slot: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    roster: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    costume: Option<u16>,
    /// DATA.BIN entry of the slot's motion bank (321 + 6s).
    #[serde(skip_serializing_if = "Option::is_none")]
    bank_entry: Option<u16>,
}

fn skeleton_fingerprint(sec: &[u8]) -> String {
    let rd = |o: usize| u32::from_le_bytes(sec[o..o + 4].try_into().unwrap());
    let (att, end) = (rd(0x68) as usize, rd(0x70) as usize);
    let nb = ((end.saturating_sub(0x100)) / 32).saturating_sub(att).min(21);
    let mut v = Vec::new();
    for k in 0..nb {
        for j in 0..3 {
            v.extend_from_slice(
                &(f32::from_le_bytes(sec[0x104 + 32 * k + 4 * j..0x108 + 32 * k + 4 * j].try_into().unwrap()).round()
                    as i32)
                    .to_le_bytes(),
            );
        }
    }
    format!("{:016x}", fnv(&v))
}

#[derive(Serialize)]
struct ImageOut {
    file: String,
    offset: usize,
    width: u32,
    height: u32,
    bpp: u8,
}

#[derive(Serialize)]
struct Manifest {
    tool: &'static str,
    version: &'static str,
    phase: u32,
    motion_banks: Vec<BankOut>,
    data_bin_size: u64,
    index_elf_offset: String,
    index_slots: usize,
    /// entries the stages and music streams sit after their NTSC-U ids (PAL: 289)
    entry_shift: u16,
    items: Vec<Item>,
}

/// When only some stages ran, keep the previous manifest's results for the
/// stages that did not run, so a partial run never drops existing outputs.
fn merge_previous(doc: &mut serde_json::Value, path: &Path, stages: &[&str]) {
    let Ok(prev) = std::fs::read(path) else { return };
    let Ok(prev): Result<serde_json::Value, _> = serde_json::from_slice(&prev) else { return };
    let ran = |s: &str| stages.contains(&s);
    if !ran("motions") {
        if let Some(b) = prev.get("motion_banks") {
            doc["motion_banks"] = b.clone();
        }
    }
    let Some(old_items) = prev["items"].as_array() else { return };
    let by_id: std::collections::HashMap<u64, &serde_json::Value> =
        old_items.iter().filter_map(|i| Some((i["id"].as_u64()?, i))).collect();
    let Some(items) = doc["items"].as_array_mut() else { return };
    for it in items {
        let Some(old) = it["id"].as_u64().and_then(|id| by_id.get(&id)) else { continue };
        let kind = it["kind"].as_str().unwrap_or("");
        let keep_files = (kind == "video" && !ran("video"))
            || (kind == "adpcm" && !ran("audio"))
            || (kind == "unknown" && !ran("raw"));
        let mut keys: Vec<&str> = Vec::new();
        if keep_files {
            keys.push("files");
        }
        if kind == "adpcm" && !ran("audio") {
            keys.extend(["clips", "duration", "rate", "layout"]);
        }
        if kind == "video" && !ran("video") {
            keys.extend(["duration", "note"]);
        }
        if !ran("models") {
            keys.push("models");
        }
        if !ran("stages") {
            keys.push("stages");
        }
        if !ran("motions") {
            keys.push("motion_bank");
            keys.push("moves");
            keys.push("cameras");
        }
        if !ran("textures") || !ran("models") || !ran("stages") {
            // images come from three stages; take the old list and add new entries
            let mut imgs: Vec<serde_json::Value> = old["images"].as_array().cloned().unwrap_or_default();
            if let Some(new) = it["images"].as_array() {
                for x in new {
                    if !imgs.iter().any(|y| y["file"] == x["file"]) {
                        imgs.push(x.clone());
                    }
                }
            }
            if !imgs.is_empty() {
                it["images"] = serde_json::Value::Array(imgs);
            }
        }
        for k in keys {
            if it.get(k).map_or(true, |v| v.is_null() || v.as_array().is_some_and(|a| a.is_empty())) {
                if let Some(v) = old.get(k) {
                    it[k] = v.clone();
                }
            }
        }
    }
}

/// Write the exact (image, palette) textures a model or stage uses.
fn write_material_pngs(out: &Path, prefix: &str, texs: &[materials::Png], images: &mut Vec<ImageOut>) -> Result<()> {
    for (k, t) in texs.iter().enumerate() {
        let file = format!("textures/{prefix}_mat{k:03}.png");
        std::fs::write(out.join(&file), &t.png)?;
        images.push(ImageOut { file, offset: 0, width: t.width, height: t.height, bpp: t.bpp });
    }
    Ok(())
}

/// Stage containers sit every 4 entries from 995 to 1059 (17 stages; NTSC-U entry ids).
fn stage_ids_hint(src: &Source, id: u16) -> bool {
    let id = src.release.ntsc_entry(id);
    (995..=1059).contains(&id) && (id - 995) % 4 == 0
}

/// Read a DATA.BIN entry, decoding the keyed prefix the way the raw stage does.
fn read_entry(src: &Source, iso: &mut iso::Iso, id: u16) -> Result<Vec<u8>> {
    let e = src.index.entries.iter().find(|e| e.id == id).with_context(|| format!("entry {id} missing"))?;
    let mut d = iso.read_at((src.data_lba as u64 + e.sector as u64) * iso::SECTOR, e.size as usize)?;
    if container::parse(&d, id).is_some() || container::looks_keyed(&d, id) {
        container::unkey(&mut d, id);
    }
    Ok(d)
}

/// Animated stage objects (see stage_obj.rs): crowd models, clips and placements per stage container.
fn export_stage_objects(src: &Source, out: &Path) -> Result<serde_json::Value> {
    let mut iso = iso::Iso::open(&src.iso)?;
    let mut all = serde_json::Map::new();
    std::fs::create_dir_all(out.join("stages"))?;
    for v in 0..17u16 {
        let id = src.release.entry(995 + 4 * v);
        let Some(e) = src.index.entries.iter().find(|e| e.id == id) else { continue };
        let raw = iso.read_at((src.data_lba as u64 + e.sector as u64) * iso::SECTOR, e.size as usize)?;
        let Some(secs) = container::parse(&raw, id) else { continue };
        let cont = read_entry(src, &mut iso, id)?;
        let (moves, banks) = (read_entry(src, &mut iso, id - 2)?, read_entry(src, &mut iso, id - 1)?);
        let mut doc = match stage_obj::export_crowd(
            &cont,
            &secs,
            &moves,
            &banks,
            &mut |f, b| Ok(std::fs::write(out.join("stages").join(f), b)?),
            &format!("{id:04}"),
        )? {
            Some(doc) => {
                eprintln!(
                    "stage {id}: {} crowd objects, {} models",
                    doc["crowd"].as_array().map_or(0, |a| a.len()),
                    doc["models"].as_object().map_or(0, |m| m.len())
                );
                doc
            }
            None => serde_json::json!({}),
        };
        // music and ambient sounds (stage_snd.rs): bank 992 + 4v, points from POS section 6
        let bank = read_entry(src, &mut iso, id - 3).unwrap_or_default();
        let points: Vec<stage_obj::Record> = secs
            .get(6)
            .and_then(|x| cont.get(x.offset as usize..(x.offset + x.size) as usize))
            .map(|s6| stage_obj::pos_lists(s6).into_iter().flatten().collect())
            .unwrap_or_default();
        let snd = stage_snd::export(
            &src.stage_snd,
            v as usize,
            &bank,
            &points,
            &mut |f, pcm, rate| {
                adpcm::write_ogg(&out.join("stages").join(format!("{f}.ogg")), &[pcm], rate)?;
                Ok(format!("stages/{f}.ogg"))
            },
            &format!("{id:04}"),
        )?;
        eprintln!("stage {id}: {} ambient sounds", snd["sounds"].as_array().map_or(0, |a| a.len()));
        doc["sound"] = snd;
        // fighter lights and shadow (section 2, stage_light.rs)
        if let Some(l) =
            secs.get(2).and_then(|x| cont.get(x.offset as usize..(x.offset + x.size) as usize)).and_then(|s2| {
                stage_light::decode(
                    s2,
                    src.shadow_alpha.get(v as usize).copied().flatten(),
                    src.shore.get(v as usize).cloned().flatten(),
                )
            })
        {
            eprintln!(
                "stage {id}: {} fighter lights, {} ambient records",
                l["lights"].as_array().map_or(0, |a| a.len()),
                l["ambient"].as_array().map_or(0, |a| a.len())
            );
            doc["light"] = l;
        }
        // camera fly-through (section 12)
        if let Some(fb) =
            secs.get(12).and_then(|x| cont.get(x.offset as usize..(x.offset + x.size) as usize)).and_then(flyby::decode)
        {
            let file = format!("stages/{id:04}_flyby.json");
            eprintln!("stage {id}: fly-through {} frames", fb["keys"].as_array().map_or(0, |a| a.len()));
            std::fs::write(out.join(&file), serde_json::to_vec(&fb)?)?;
            doc["flyby"] = file.into();
        }
        if doc.as_object().is_some_and(|o| !o.is_empty()) {
            all.insert(id.to_string(), doc);
        }
    }
    Ok(serde_json::Value::Object(all))
}

/// Mode select (main menu): 2DL layouts of entries 18 and 1110, help texts (entry 7), sounds (see menu.rs).
fn export_menu(src: &Source, out: &Path) -> Result<serde_json::Value> {
    let mut iso = iso::Iso::open(&src.iso)?;
    let dir = out.join("menu");
    std::fs::create_dir_all(&dir)?;
    let mut layouts = serde_json::Map::new();
    for id in [18u16, 1110, 1111, 1113] {
        let l = menu::layout(&read_entry(src, &mut iso, id)?).with_context(|| format!("entry {id}: no 2DL layout"))?;
        let file = format!("menu/layout_{id:04}.json");
        std::fs::write(out.join(&file), serde_json::to_vec(&l)?)?;
        layouts.insert(id.to_string(), file.into());
    }
    let msgs = menu::messages(&read_entry(src, &mut iso, 7)?);
    std::fs::write(dir.join("messages.json"), serde_json::to_vec(&msgs)?)?;
    // in-fight pause help lines (entry 9, message ids 0x95..)
    let pause_msgs = menu::messages(&read_entry(src, &mut iso, 9)?);
    std::fs::write(dir.join("messages_0009.json"), serde_json::to_vec(&pause_msgs)?)?;
    // COMMAND LIST help line (entry 11, message 3 = id 0xe2)
    std::fs::write(
        dir.join("messages_0011.json"),
        serde_json::to_vec(&menu::messages(&read_entry(src, &mut iso, 11)?))?,
    )?;
    let bank = read_entry(src, &mut iso, 3)?;
    let mut se = serde_json::Map::new();
    for &(id, off, rate) in &src.select.menu_se {
        let file = format!("menu/se_{id:02}.ogg");
        adpcm::write_ogg(&out.join(&file), &[select::sound(&bank, off)], rate)?;
        se.insert(id.to_string(), file.into());
    }
    let font = match &src.font6 {
        Some((w, h, rgba, meta)) => {
            tim2::write_png(&dir.join("font6.png"), *w, *h, rgba)?;
            let mut m = meta.clone();
            m["image"] = "menu/font6.png".into();
            Some(m)
        }
        None => None,
    };
    // in-fight banners and announcer (fight_ui.rs)
    let fight = match (
        read_entry(src, &mut iso, 2),
        read_entry(src, &mut iso, 5),
        read_entry(src, &mut iso, 1097),
        read_entry(src, &mut iso, 1098),
    ) {
        (Ok(g), Ok(a), Ok(h), Ok(p)) => match fight_ui::export(
            &src.fight_ui,
            &src.fighter_snd,
            &fight_ui::Banks { glyphs: &g, se: &bank, announcer: &a, hud: &h, plates: &p },
            out,
        ) {
            Ok(v) => {
                std::fs::write(out.join("ui/fight.json"), serde_json::to_vec(&v)?)?;
                Some("ui/fight.json")
            }
            Err(e) => {
                eprintln!("fight banners: {e:#}");
                None
            }
        },
        _ => None,
    };
    // movies: owner labels, the game's cut / audio start and its subtitles as WebVTT (movies.rs)
    let mut movie_docs = Vec::new();
    for m in src.movies.iter().filter(|m| !m.label.is_empty()) {
        let sub = match m.group.map(|g| read_entry(src, &mut iso, 27 + g as u16)) {
            Some(Ok(d)) if !m.cues.is_empty() => {
                let f = format!("video/{:04}.vtt", m.entry);
                std::fs::create_dir_all(out.join("video"))?;
                std::fs::write(out.join(&f), movies::vtt(m, &movies::lines(&d)))?;
                Some(f)
            }
            _ => None,
        };
        movie_docs.push(movies::doc(m, sub));
    }
    std::fs::create_dir_all(out.join("ui"))?;
    // VS / loading screen pictures and the arcade stage ladder (vs_screen.rs)
    let vs = match vs_screen::export(&src.vs, &mut |id| read_entry(src, &mut iso, id), out) {
        Ok(v) => {
            std::fs::write(out.join("ui/vs.json"), serde_json::to_vec(&v)?)?;
            Some("ui/vs.json")
        }
        Err(e) => {
            eprintln!("vs screen: {e:#}");
            None
        }
    };
    // THEATER cells, page sets (pictures, text and narration in out/ only) and font 7 (theater.rs)
    let theater = match theater::export(&src.theater, &src.fighter_snd, &mut |id| read_entry(src, &mut iso, id), out) {
        Ok(mut v) => {
            if let Some((w, h, px, meta)) = src.font7.clone() {
                tim2::write_png(&out.join("ui/font7.png"), w, h, &px)?;
                let mut meta = meta;
                meta["image"] = "ui/font7.png".into();
                v["font7"] = meta;
            }
            std::fs::write(out.join("ui/theater.json"), serde_json::to_vec(&v)?)?;
            Some("ui/theater.json")
        }
        Err(e) => {
            eprintln!("theater: {e:#}");
            None
        }
    };
    std::fs::write(out.join("ui/story.json"), serde_json::to_vec(&src.story)?)?;
    std::fs::write(out.join("ui/movies.json"), serde_json::to_vec(&movie_docs)?)?;
    eprintln!(
        "mode select: 2 layouts, {} messages, {} sounds, font {}",
        msgs.len(),
        se.len(),
        if font.is_some() { "found" } else { "missing" }
    );
    Ok(
        serde_json::json!({ "layouts": layouts, "messages": "menu/messages.json", "se": se, "font": font, "fight": fight, "movies": "ui/movies.json", "pause_messages": "menu/messages_0009.json", "cmdlist_messages": "menu/messages_0011.json", "vs": vs, "theater": theater, "story": "ui/story.json" }),
    )
}

/// Character select screen: background atlas, sound effects and confirm voices (see select.rs).
fn export_select(src: &Source, out: &Path) -> Result<serde_json::Value> {
    let mut iso = iso::Iso::open(&src.iso)?;
    let mut read = |id: u16| -> Result<Vec<u8>> {
        let e = src.index.entries.iter().find(|e| e.id == id).with_context(|| format!("entry {id} missing"))?;
        iso.read_at((src.data_lba as u64 + e.sector as u64) * iso::SECTOR, e.size as usize)
    };
    let dir = out.join("select");
    std::fs::create_dir_all(&dir)?;
    let mut movie = read(117)?;
    if container::parse(&movie, 117).is_some() || container::looks_keyed(&movie, 117) {
        container::unkey(&mut movie, 117);
    }
    let (frames, w, h) = select::background(&movie, &out.join("tmp/select_bg"), &dir.join("bg_atlas.jpg"))?;
    let (se, voices) = select::sounds(&src.select, &read(3)?, &read(5)?, &dir)?;
    eprintln!(
        "select screen: {frames} background frames, {} sounds, {} voices",
        se.len(),
        voices.iter().flatten().count()
    );
    Ok(serde_json::json!({
        "background": { "file": "select/bg_atlas.jpg", "frames": frames, "width": w, "height": h, "cols": select::ATLAS_COLS, "fps": 30 },
        "se": { "move": se.first(), "confirm": se.get(1) },
        "voices": voices,
        "music": { "entry": 277, "song": 0 },
    }))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn done(p: &Path) -> bool {
    p.metadata().map(|m| m.len() > 0).unwrap_or(false)
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Info { iso } => {
            let src = open_source(&iso)?;
            let mut iso = iso::Iso::open(&src.iso)?;
            println!(
                "DATA.BIN: {} bytes at sector {}; index at ELF+{:#x}, {} slots, {} unique files",
                src.data_size,
                src.data_lba,
                src.index.elf_offset,
                src.index.slots,
                src.index.entries.len()
            );
            let mut stats: std::collections::BTreeMap<String, (usize, u64)> = Default::default();
            for e in &src.index.entries {
                let off = (src.data_lba as u64 + e.sector as u64) * iso::SECTOR;
                let head = iso.read_at(off, 64.min(e.size as usize))?;
                let kind = classify::classify(&head, || {
                    if e.size < (64 << 20) { iso.read_at(off, e.size as usize).unwrap_or_default() } else { vec![] }
                });
                let s = stats.entry(format!("{kind:?}")).or_default();
                s.0 += 1;
                s.1 += e.size as u64;
            }
            for (k, (n, b)) in stats {
                println!("  {k:<8} {n:>4} files {:>9.1} MB", b as f64 / 1e6);
            }
        }
        Cmd::Convert { iso, out, only, no_webm, rate, jobs } => {
            if let Some(j) = jobs {
                rayon::ThreadPoolBuilder::new().num_threads(j).build_global().ok();
            }
            let stages: Vec<&str> = only.split(',').map(str::trim).collect();
            let src = open_source(&iso)?;
            let has_ffmpeg = video::ffmpeg_available();
            if stages.contains(&"video") && !has_ffmpeg {
                eprintln!("warning: ffmpeg not found on PATH; video will be skipped");
            }
            for d in ["video", "audio", "raw", "tmp", "models", "stages", "textures"] {
                std::fs::create_dir_all(out.join(d))?;
            }
            let total = src.index.entries.len();
            let counter = AtomicUsize::new(0);
            let mut items: Vec<Item> = src
                .index
                .entries
                .par_iter()
                .map(|e| -> Item {
                    let mut item = Item {
                        entry: e.clone(),
                        kind: Kind::Unknown,
                        files: vec![],
                        layout: None,
                        rate: None,
                        duration: None,
                        head: String::new(),
                        error: None,
                        note: None,
                        images: vec![],
                        sections: None,
                        models: vec![],
                        stages: vec![],
                        clips: vec![],
                        motion_bank: None,
                        cameras: None,
                        moves: None,
                        keyed: false,
                    };
                    if let Err(err) = convert_one(&src, e, &out, &stages, no_webm, rate, has_ffmpeg, &mut item) {
                        item.error = Some(format!("{err:#}"));
                    }
                    let n = counter.fetch_add(1, Ordering::Relaxed) + 1;
                    eprintln!("[{n:>4}/{total}] #{:04} {:?} {}", e.id, item.kind, item.error.as_deref().unwrap_or(""));
                    item
                })
                .collect();
            items.sort_by_key(|i| i.entry.id);
            // Characters from the game's slot table: model entries 322 + 6s and 323 + 6s belong to
            // slot s, whose roster index names the fighter (verified against PCSX2 captures for
            // Paul and Kazuya, the name plates in entry 241 and renders of every model). Slots the
            // table gives to Force hold byte-identical copies of other fighters' models; slots 92/93
            // (listed as Paul) hold a placeholder mannequin and an empty model.
            let slot_of = |e: u16| (e >= 322 && (e - 322) % 6 < 2).then(|| ((e - 322) / 6) as usize);
            let roster_name = |s: usize| -> Option<String> {
                let (r, _) = *src.character_slots.get(s)?;
                src.character_names.get(r as usize).cloned()
            };
            let mut by_mesh: std::collections::HashMap<String, String> = Default::default();
            let mut first: std::collections::HashMap<String, u16> = Default::default();
            for it in &mut items {
                let id = it.entry.id;
                for mo in &mut it.models {
                    let Some(s) = slot_of(id) else { continue };
                    let name = match (s, roster_name(s)) {
                        (92 | 93, _) => Some("Placeholder slots".to_string()),
                        (_, Some(n)) if n == "Force" => Some(
                            by_mesh
                                .get(&mo.mesh)
                                .map(|o| format!("Force slot: {o} copy"))
                                .unwrap_or_else(|| "Force slot".to_string()),
                        ),
                        (_, n) => n,
                    };
                    if let Some(n) = &name {
                        if !n.contains("slot") && !n.contains("Placeholder") {
                            by_mesh.entry(mo.mesh.clone()).or_insert_with(|| n.clone());
                        }
                    }
                    mo.character = name.as_ref().map(|n| *first.entry(n.clone()).or_insert(id));
                    mo.character_name = name;
                    mo.slot = Some(s);
                    if let Some(&(r, c)) = src.character_slots.get(s) {
                        mo.roster = Some(r);
                        mo.costume = Some(c);
                    }
                    mo.bank_entry = Some(321 + 6 * s as u16);
                }
            }
            // Stage k (in DATA.BIN order) is slot k of the game's stage name table.
            for (k, it) in items.iter_mut().filter(|i| !i.stages.is_empty()).enumerate() {
                if let Some(n) = src.stage_names.get(k) {
                    for st in &mut it.stages {
                        st.name = Some(n.clone());
                        if let Some(c) = arena::measured_camera(Some(n)) {
                            let (f, a) = (st.camera.fighters, std::mem::take(&mut st.camera.areas));
                            st.camera = arena::StageCamera { fighters: f, areas: a, ..c };
                        }
                    }
                }
            }
            let objects_doc = if stages.contains(&"objects") {
                match export_stage_objects(&src, &out) {
                    Ok(v) => Some(v),
                    Err(e) => {
                        eprintln!("stage objects: {e:#}");
                        None
                    }
                }
            } else {
                None
            };
            let menu_doc = if stages.contains(&"menu") {
                match export_menu(&src, &out) {
                    Ok(v) => Some(v),
                    Err(e) => {
                        eprintln!("mode select: {e:#}");
                        None
                    }
                }
            } else {
                None
            };
            // sounds of the fighters' round moves (fighter_snd.rs)
            if stages.contains(&"motions") {
                let mut iso = iso::Iso::open(&src.iso)?;
                let se = read_entry(&src, &mut iso, 3).unwrap_or_default();
                let mut n = 0;
                for it in items.iter_mut() {
                    let id = it.entry.id;
                    if id < 320 || (id - 320) % 6 != 0 {
                        continue;
                    }
                    let Some(mv) = it.moves.as_mut() else { continue };
                    let Some(rounds) = mv.rounds.as_mut() else { continue };
                    let slot = ((id - 320) / 6) as usize;
                    let ee = read_entry(&src, &mut iso, id + 4).unwrap_or_default();
                    let iop = read_entry(&src, &mut iso, id + 5).unwrap_or_default();
                    mv.lines = Some(fighter_snd::resolve(
                        &src.fighter_snd,
                        slot,
                        rounds,
                        &fighter_snd::Banks { se: &se, ee_voice: &ee, iop_voice: &iop },
                        &out,
                    )?);
                    n += 1;
                }
                eprintln!("fighter round sounds: {n} move lists");
            }
            let select_doc = if stages.contains(&"select") && has_ffmpeg {
                match export_select(&src, &out) {
                    Ok(v) => Some(v),
                    Err(e) => {
                        eprintln!("select screen: {e:#}");
                        None
                    }
                }
            } else {
                None
            };
            if std::env::var_os("T4_KEEP_TMP").is_none() {
                std::fs::remove_dir_all(out.join("tmp")).ok();
            }
            let mut motion_banks = Vec::new();
            if stages.contains(&"motions") {
                std::fs::create_dir_all(out.join("motions"))?;
                let skel = REF_SKELETON.lock().unwrap().clone().unwrap_or_default();
                let banks = std::mem::take(&mut *BANKS.lock().unwrap());
                let results: Vec<Result<BankOut>> = banks
                    .par_iter()
                    .map(|(h, id, bytes)| {
                        let name = format!("{h:016x}");
                        let bank = motion::parse_bank(bytes).context("bank vanished")?;
                        let (n, frames) =
                            export_motion::export(bytes, &bank, &skel, &out.join("motions"), &name, 60.0)?;
                        eprintln!("motion bank {name} (entry {id}): {n} motions, {frames} frames");
                        Ok(BankOut { name, first_entry: *id, motions: n, frames })
                    })
                    .collect();
                for r in results {
                    motion_banks.push(r?);
                }
                motion_banks.sort_by_key(|b| b.first_entry);
            }
            let manifest = Manifest {
                motion_banks,
                tool: "t4conv",
                version: env!("CARGO_PKG_VERSION"),
                phase: 3,
                data_bin_size: src.data_size,
                index_elf_offset: format!("{:#x}", src.index.elf_offset),
                index_slots: src.index.slots,
                entry_shift: src.release.entry(995) - 995,
                items,
            };
            let mut doc = serde_json::to_value(&manifest)?;
            merge_previous(&mut doc, &out.join("manifest.json"), &stages);
            for (key, v) in [("menu", menu_doc), ("stage_objects", objects_doc)] {
                match v {
                    Some(v) => doc[key] = v,
                    None => {
                        if let Some(v) = std::fs::read(out.join("manifest.json"))
                            .ok()
                            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                            .and_then(|p| p.get(key).cloned())
                        {
                            doc[key] = v;
                        }
                    }
                }
            }
            match select_doc {
                Some(v) => doc["select"] = v,
                None => {
                    if let Some(v) = std::fs::read(out.join("manifest.json"))
                        .ok()
                        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                        .and_then(|p| p.get("select").cloned())
                    {
                        doc["select"] = v;
                    }
                }
            }
            std::fs::write(out.join("manifest.json"), serde_json::to_vec(&doc)?)?;
            gallery::write(&out)?;
            let errs = manifest.items.iter().filter(|i| i.error.is_some()).count();
            println!("done: {} entries, {errs} errors. Run `t4conv serve {}`", manifest.items.len(), out.display());
        }
        Cmd::Serve { dir, port } => gallery::serve(&dir, port)?,
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn convert_one(
    src: &Source,
    e: &index::Entry,
    out: &Path,
    stages: &[&str],
    no_webm: bool,
    rate: Option<u32>,
    has_ffmpeg: bool,
    item: &mut Item,
) -> Result<()> {
    let mut iso = iso::Iso::open(&src.iso)?;
    let off = (src.data_lba as u64 + e.sector as u64) * iso::SECTOR;
    let head = iso.read_at(off, 64.min(e.size as usize))?;
    item.head = hex(&head);
    let is_video = head.len() >= 4 && head[..3] == [0, 0, 1] && matches!(head[3], 0xb3 | 0xba);
    let body = if is_video { vec![] } else { iso.read_at(off, e.size as usize)? };
    item.kind = classify::classify(&head, || body.clone());
    let name = format!("{:04}", e.id);
    match item.kind {
        Kind::Video => {
            if !stages.contains(&"video") || !has_ffmpeg {
                return Ok(());
            }
            let mp4 = out.join(format!("video/{name}.mp4"));
            let webm = out.join(format!("video/{name}.webm"));
            let jpg = out.join(format!("video/{name}.jpg"));
            let need = !done(&mp4) || (!no_webm && !done(&webm)) || !done(&jpg);
            if need {
                let tmp = out.join(format!("tmp/{name}.m2v"));
                let wav = out.join(format!("tmp/{name}.wav"));
                let (raw, adpcm_data) = video::demux(&iso.read_at(off, e.size as usize)?);
                // audio: interleaved PS-ADPCM, layout detected like the sound banks; sample rate
                // chosen so the audio length matches the video (44.1 kHz on the checked entries)
                let audio = if adpcm_data.is_empty() {
                    None
                } else {
                    let layout = adpcm::detect_stereo(&adpcm_data);
                    let chans = adpcm::decode(&adpcm_data, layout);
                    let secs = video::picture_count(&raw) as f64 / 29.97;
                    let n = chans.first().map(|c| c.len()).unwrap_or(0) as f64;
                    let rate = [22050u32, 32000, 44100, 48000]
                        .into_iter()
                        .min_by(|a, b| ((n / *a as f64) - secs).abs().total_cmp(&((n / *b as f64) - secs).abs()))
                        .unwrap();
                    adpcm::write_wav(&wav, &chans, rate)?;
                    item.note = Some(format!("audio: {} ch, {rate} Hz", layout.channels));
                    Some(wav.clone())
                };
                std::fs::write(&tmp, &raw)?;
                if !done(&jpg) {
                    video::poster(&tmp, &jpg)?;
                }
                if !done(&mp4) {
                    let first = video::to_mp4(&tmp, audio.as_deref(), &mp4);
                    // Detect failures or early aborts on damaged streams and retry on a cleaned copy.
                    let expected = video::picture_count(&raw) as f64 / 29.97;
                    if first.is_err() || video::duration(&mp4).unwrap_or(0.0) < expected * 0.9 {
                        let (clean, dropped) = video::sanitize(&raw, &out.join(format!("tmp/{name}.gop.m2v")))?;
                        eprintln!("#{name}: damaged stream, dropped {dropped} GOP(s) and re-encoding");
                        std::fs::write(&tmp, clean)?;
                        std::fs::remove_file(&mp4).ok();
                        std::fs::remove_file(&jpg).ok();
                        video::poster(&tmp, &jpg)?;
                        video::to_mp4(&tmp, audio.as_deref(), &mp4)?;
                        item.error = None;
                        item.note = Some(format!("{dropped} damaged GOP(s) removed"));
                    }
                }
                if !no_webm && !done(&webm) {
                    video::to_webm(&tmp, audio.as_deref(), &webm)?;
                }
                std::fs::remove_file(&tmp).ok();
                std::fs::remove_file(&wav).ok();
            }
            item.duration = video::duration(&mp4);
            item.files.push(format!("video/{name}.mp4"));
            if done(&webm) {
                item.files.push(format!("video/{name}.webm"));
            }
            item.files.push(format!("video/{name}.jpg"));
        }
        Kind::Adpcm => {
            let body = &body[..classify::trim_padding(&body)];
            // Music streams (277-279) are stereo with a 0x200 interleave; the smoothness test
            // misses them, the left/right correlation does not.
            let (st, corr) = adpcm::stereo_score(body);
            let layout = if corr > 0.5 { st } else { adpcm::detect_layout(body) };
            // Headerless audio: the true rate is set by game code. Long stereo
            // streams (music) are assumed 44.1 kHz, mono banks 22.05 kHz.
            let r = rate.unwrap_or(if layout.channels == 2 { 44100 } else { 22050 });
            item.layout = Some(layout);
            item.rate = Some(r);
            item.duration = Some((body.len() / 16 * 28 / layout.channels as usize) as f64 / r as f64);
            if !stages.contains(&"audio") {
                return Ok(());
            }
            let wav = out.join(format!("audio/{name}.wav"));
            let ogg = out.join(format!("audio/{name}.ogg"));
            if !done(&wav) || !done(&ogg) {
                let pcm = adpcm::decode(&body, layout);
                adpcm::write_wav(&wav, &pcm, r)?;
                adpcm::write_ogg(&ogg, &pcm, r)?;
            }
            item.files.push(format!("audio/{name}.ogg"));
            item.files.push(format!("audio/{name}.wav"));
            // Music streams: the game's songs (bgm.rs), each its own clip (intro + loop body, then
            // the ending segment if the song has one); loop start in the manifest.
            let songs: Vec<&bgm::Song> = src.songs.iter().filter(|s| s.entry == e.id).collect();
            if !songs.is_empty() && layout.channels == 2 {
                std::fs::create_dir_all(out.join(format!("audio/{name}")))?;
                for so in songs {
                    let data = so.data(body, true);
                    if data.is_empty() {
                        continue;
                    }
                    let file = format!("audio/{name}/song_{:02}.ogg", so.index);
                    let path = out.join(&file);
                    if !done(&path) {
                        adpcm::write_ogg(&path, &adpcm::decode(&data, layout), r)?;
                    }
                    let start = so.segments[so.chain[0]].start;
                    item.clips.push(ClipOut {
                        file,
                        offset: start,
                        duration: (data.len() / 1024 * 896) as f64 / r as f64,
                        name: Some(so.name.clone()),
                        song: Some(so.index),
                        loop_start: so.loop_start_samples().map(|n| n as f64 / r as f64),
                        loop_end: so.ending.map(|_| (so.data(body, false).len() / 1024 * 896) as f64 / r as f64),
                    });
                }
            } else
            // Split banks and long streams into individual clips (music: tracks between silences).
            {
                let clips = if layout.channels == 1 {
                    adpcm::split_clips(&body, 64)
                } else {
                    adpcm::split_clips_stereo(body, layout, 256)
                };
                if clips.len() > 1 {
                    std::fs::create_dir_all(out.join(format!("audio/{name}")))?;
                    for (n, c) in clips.iter().enumerate() {
                        let file = format!("audio/{name}/{n:04}.ogg");
                        let path = out.join(&file);
                        if !done(&path) {
                            let pcm = adpcm::decode(&body[c.clone()], layout);
                            adpcm::write_ogg(&path, &pcm, r)?;
                        }
                        item.clips.push(ClipOut {
                            file,
                            offset: c.start,
                            duration: (c.len() / 16 * 28 / layout.channels as usize) as f64 / r as f64,
                            name: None,
                            song: None,
                            loop_start: None,
                            loop_end: None,
                        });
                    }
                }
            }
        }
        Kind::Unknown => {
            item.sections = container::parse(&body, e.id);
            // Containers (and some other files) have a keyed 4 KiB prefix; decode it.
            let body = if item.sections.is_some() || container::looks_keyed(&body, e.id) {
                let mut b = body.clone();
                container::unkey(&mut b, e.id);
                item.keyed = true;
                b
            } else {
                body
            };
            if stages.contains(&"motions") {
                // a motion bank is section 0 of a container, or a whole non-container file
                let range = match item.sections.as_ref().and_then(|v| v.first()) {
                    Some(sec) => Some((sec.offset as usize, sec.offset as usize + sec.size as usize)),
                    None => Some((0, body.len())),
                };
                // the common bank (entry 19) is a keyed whole-file bank that looks_keyed misses
                let unkeyed;
                let body = if item.sections.is_none() && !item.keyed && motion::parse_bank(&body).is_none() && {
                    let mut b = body.clone();
                    container::unkey(&mut b, e.id);
                    let ok = motion::parse_bank(&b).is_some();
                    unkeyed = b;
                    ok
                } {
                    item.keyed = true;
                    &unkeyed
                } else {
                    &body
                };
                // move lists: small entry of a character slot (320 + 6s)
                if e.id >= 320 && (e.id - 320) % 6 == 0 && item.sections.is_none() {
                    let mut b = body.clone();
                    if !item.keyed {
                        container::unkey(&mut b, e.id);
                    }
                    if let Some((own, common)) = movelist::motion_slots(&b) {
                        let s = ((e.id - 320) / 6) as usize;
                        let costume = src.character_slots.get(s).map_or(0, |r| r.1 as i32);
                        let rounds = movelist::rounds(&b, costume, src.character_ids.get(s).copied().unwrap_or(0));
                        item.moves =
                            Some(MovesOut { own, common, hands: movelist::hand_timelines(&b), rounds, lines: None });
                        // the pause menu's COMMAND LIST rows of this slot (block 15); kept in out/ only
                        let rows: Vec<_> = movelist::command_list(&b)
                            .into_iter()
                            .map(|(n, c, t)| serde_json::json!([n, c, t]))
                            .collect();
                        if !rows.is_empty() {
                            let _ = std::fs::create_dir_all(out.join("ui/cmdlist"));
                            let _ = std::fs::write(
                                out.join(format!("ui/cmdlist/slot_{s:02}.json")),
                                serde_json::to_vec(&rows).unwrap_or_default(),
                            );
                        }
                    }
                }
                if let Some((a, b)) = range {
                    if b <= body.len() && motion::parse_bank(&body[a..b]).is_some() {
                        let h = fnv(&body[a..b]);
                        let mut banks = BANKS.lock().unwrap();
                        if !banks.iter().any(|x| x.0 == h) {
                            banks.push((h, e.id, body[a..b].to_vec()));
                        }
                        item.motion_bank = Some(format!("motions/{h:016x}"));
                        // section 1 of a fighter's bank entry: its 32 hand poses
                        if let Some(hs) = item.sections.as_deref().and_then(|v| v.get(1)) {
                            if let Some(poses) = body
                                .get(hs.offset as usize..(hs.offset + hs.size) as usize)
                                .and_then(motion::hand_poses)
                            {
                                std::fs::create_dir_all(out.join("motions"))?;
                                export_motion::export_hands(&poses, &out.join("motions"), &format!("{h:016x}"))?;
                            }
                        }
                        // section 4: the fighter's intro / win-pose cameras
                        if let Some(cs) = item.sections.as_deref().and_then(|v| v.get(4)) {
                            if let Some(doc) = body
                                .get(cs.offset as usize..(cs.offset + cs.size) as usize)
                                .and_then(flyby::decode_bank)
                            {
                                std::fs::create_dir_all(out.join("motions"))?;
                                let file = format!("motions/{h:016x}.cams.json");
                                std::fs::write(out.join(&file), serde_json::to_vec(&doc)?)?;
                                item.cameras = Some(file);
                            }
                        }
                    }
                }
            }
            if stages.contains(&"stages") {
                for (n, sec) in item.sections.iter().flatten().enumerate() {
                    let (a, b) = (sec.offset as usize, sec.offset as usize + sec.size as usize);
                    if b > body.len() || !stage::is_stage(&body[a..b]) {
                        continue;
                    }
                    // stage index k in DATA.BIN order -> game stage name
                    let stage_name = {
                        let k = src
                            .index
                            .entries
                            .iter()
                            .filter(|x| x.id < e.id)
                            .filter(|x| stage_ids_hint(src, x.id))
                            .count();
                        src.stage_names.get(k).cloned()
                    };
                    // animated rigs (helicopters, panels): motion from the stage's move lists and motion banks
                    let rd = |id: u16, iso: &mut iso::Iso| -> Option<Vec<u8>> {
                        let x = src.index.entries.iter().find(|x| x.id == id)?;
                        let mut d =
                            iso.read_at((src.data_lba as u64 + x.sector as u64) * iso::SECTOR, x.size as usize).ok()?;
                        if container::parse(&d, id).is_some() || container::looks_keyed(&d, id) {
                            container::unkey(&mut d, id);
                        }
                        Some(d)
                    };
                    let v = (src.release.ntsc_entry(e.id).wrapping_sub(995) / 4) as usize;
                    let rig = if stage_ids_hint(src, e.id) {
                        rd(e.id - 2, &mut iso).zip(rd(e.id - 1, &mut iso))
                    } else {
                        None
                    };
                    let Some((glb, st, camera)) = item.sections.as_deref().and_then(|secs| {
                        arena::export(
                            &body,
                            secs,
                            n,
                            v,
                            stage_name.as_deref(),
                            rig.as_ref().map(|(m, b)| (&m[..], &b[..], v)),
                            &format!("stage_{name}_{n:02}"),
                        )
                    }) else {
                        continue;
                    };
                    let file = format!("stages/{name}_{n:02}.glb");
                    write_material_pngs(out, &format!("{name}_{n:02}"), &st.textures, &mut item.images)?;
                    std::fs::write(out.join(&file), glb)?;
                    item.stages.push(StageOut {
                        file,
                        section: n,
                        batches: st.batches,
                        vertices: st.verts,
                        triangles: st.tris,
                        materials: st.materials,
                        unresolved_batches: st.unresolved,
                        overlay_dropped: st.overlay_dropped,
                        name: None,
                        camera,
                    });
                }
            }
            if stages.contains(&"models") {
                for (n, sec) in item.sections.iter().flatten().enumerate() {
                    let (a, b) = (sec.offset as usize, sec.offset as usize + sec.size as usize);
                    if b > body.len() || !chr::is_chr(&body[a..b]) {
                        continue;
                    }
                    let Some(model) = chr::parse(&body[a..b]) else { continue };
                    REF_SKELETON.lock().unwrap().get_or_insert_with(|| model.bones.clone());
                    let file = format!("models/{name}_{n:02}.glb");
                    // cloth (CLT section 9 after the model: jacket and shirt tails the game simulates)
                    let sec = |k: usize| {
                        let c = item.sections.as_deref()?.get(n + k)?;
                        body.get(c.offset as usize..c.offset as usize + c.size as usize)
                    };
                    let cloth = cloth::parse(sec(9).unwrap_or_default(), sec(12).unwrap_or_default());
                    // its texture bank: section 10 after the model (own VRAM image + palette at block 0)
                    let cloth_tex = item
                        .sections
                        .as_deref()
                        .and_then(|secs| secs.get(n + 10))
                        .map(|c| c.offset as usize..c.offset as usize + c.size as usize);
                    let own_tex = n
                        .checked_sub(3)
                        .and_then(|t| item.sections.as_deref()?.get(t))
                        .filter(|t| t.size > 0)
                        .map(|t| t.offset as usize..t.offset as usize + t.size as usize);
                    let (glb, st) = export_chr::export(
                        &model,
                        &body,
                        &format!("chr_{name}_{n:02}"),
                        cloth.as_ref(),
                        cloth_tex,
                        own_tex,
                        &mut |_, _| {},
                    );
                    write_material_pngs(out, &format!("{name}_{n:02}"), &st.textures, &mut item.images)?;
                    std::fs::write(out.join(&file), glb)?;
                    item.models.push(ModelOut {
                        file,
                        section: n,
                        bones: st.bones,
                        vertices: st.verts,
                        triangles: st.tris,
                        materials: st.materials,
                        unresolved_batches: st.unresolved,
                        mesh: format!("{:016x}", fnv(&body[a..b])),
                        skeleton: skeleton_fingerprint(&body[a..b]),
                        character: None,
                        character_name: None,
                        slot: None,
                        roster: None,
                        costume: None,
                        bank_entry: None,
                    });
                }
            }
            if stages.contains(&"textures") {
                // Raw GS texture uploads (character/stage/effect textures without TIM2 headers).
                let ups = gs::scan_uploads(&body);
                for (n, t) in gs::textures(&body, &ups).into_iter().enumerate() {
                    let file = format!("textures/{name}_gs{n:03}.png");
                    let path = out.join(&file);
                    if !done(&path) {
                        tim2::write_png(&path, t.width, t.height, &t.rgba)?;
                    }
                    item.images.push(ImageOut { file, offset: 0, width: t.width, height: t.height, bpp: t.bpp });
                }
                for (n, pic) in tim2::scan(&body).into_iter().enumerate() {
                    let file = format!("textures/{name}_{n:03}.png");
                    let path = out.join(&file);
                    if !done(&path) {
                        tim2::write_png(&path, pic.width, pic.height, &pic.rgba)?;
                    }
                    item.images.push(ImageOut {
                        file,
                        offset: pic.offset,
                        width: pic.width,
                        height: pic.height,
                        bpp: pic.bpp,
                    });
                }
            }
            if !stages.contains(&"raw") {
                return Ok(());
            }
            let p = out.join(format!("raw/{name}.bin"));
            if !done(&p) {
                std::fs::write(&p, &body)?;
            }
            item.files.push(format!("raw/{name}.bin"));
        }
    }
    Ok(())
}
