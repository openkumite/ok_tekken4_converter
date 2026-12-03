//! Static web gallery (HTML5 + CSS3 + ES modules + three.js) and a small
//! local HTTP server with Range support so videos can seek.
use anyhow::{Context, Result};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path};

const FILES: &[(&str, &str)] = &[
    ("index.html", include_str!("../gallery/index.html")),
    ("style.css", include_str!("../gallery/style.css")),
    ("app.js", include_str!("../gallery/app.js")),
    ("viewer3d.js", include_str!("../gallery/viewer3d.js")),
    ("ps2rig.js", include_str!("../gallery/ps2rig.js")),
    ("select.js", include_str!("../gallery/select.js")),
    ("menu.js", include_str!("../gallery/menu.js")),
    ("ps2draw.js", include_str!("../gallery/ps2draw.js")),
    ("stagesound.js", include_str!("../gallery/stagesound.js")),
    ("fightui.js", include_str!("../gallery/fightui.js")),
    ("pause.js", include_str!("../gallery/pause.js")),
    ("cmdlist.js", include_str!("../gallery/cmdlist.js")),
    ("theater.js", include_str!("../gallery/theater.js")),
    ("vsscreen.js", include_str!("../gallery/vsscreen.js")),
];

pub fn write(out: &Path) -> Result<()> {
    for (name, body) in FILES {
        std::fs::write(out.join(name), body)?;
    }
    Ok(())
}

fn mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css",
        "js" => "text/javascript",
        "json" => "application/json",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "glb" => "model/gltf-binary",
        _ => "application/octet-stream",
    }
}

pub fn serve(dir: &Path, port: u16) -> Result<()> {
    let root = dir.canonicalize().with_context(|| format!("{} not found; run convert first", dir.display()))?;
    let server = tiny_http::Server::http(("127.0.0.1", port)).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!("gallery: http://127.0.0.1:{port}/  (Ctrl+C to stop)");
    for req in server.incoming_requests() {
        let url = req.url().split('?').next().unwrap_or("/").to_string();
        let rel = url.trim_start_matches('/');
        let rel = if rel.is_empty() { "index.html" } else { rel };
        let rel_path = Path::new(rel);
        if rel_path.components().any(|c| !matches!(c, Component::Normal(_))) {
            req.respond(tiny_http::Response::empty(400)).ok();
            continue;
        }
        let path = root.join(rel_path);
        let Ok(mut f) = std::fs::File::open(&path) else {
            req.respond(tiny_http::Response::empty(404)).ok();
            continue;
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let ct = tiny_http::Header::from_bytes("Content-Type", mime(&path)).unwrap();
        let ar = tiny_http::Header::from_bytes("Accept-Ranges", "bytes").unwrap();
        let range = req
            .headers()
            .iter()
            .find(|h| h.field.equiv("Range"))
            .and_then(|h| h.value.as_str().strip_prefix("bytes=").map(str::to_string));
        if let Some((a, b)) = range.as_deref().and_then(|r| r.split_once('-')) {
            let last = len.saturating_sub(1);
            let (start, end) = if a.is_empty() {
                // suffix range: the last N bytes
                let n: u64 = b.parse().unwrap_or(0);
                (len.saturating_sub(n), last)
            } else {
                (a.parse().unwrap_or(0), b.parse().unwrap_or(last).min(last))
            };
            if start <= end && start < len {
                f.seek(SeekFrom::Start(start)).ok();
                let n = end - start + 1;
                let cr = tiny_http::Header::from_bytes("Content-Range", format!("bytes {start}-{end}/{len}")).unwrap();
                let resp = tiny_http::Response::new(206.into(), vec![ct, ar, cr], f.take(n), Some(n as usize), None);
                req.respond(resp).ok();
                continue;
            }
        }
        let resp = tiny_http::Response::new(200.into(), vec![ct, ar], f, Some(len as usize), None);
        req.respond(resp).ok();
    }
    Ok(())
}
