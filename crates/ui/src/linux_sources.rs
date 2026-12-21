//! Linux HTTPS clients for Discover (Wallhaven, NASA Live Loops, Wikimedia Commons,
//! and Steam Workshop browse) plus local wallpaper file import helpers.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::archive;

fn downloads_dir() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local/share"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("frame-rust").join("downloads")
}

fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(48));
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "wallpaper".to_string()
    } else {
        trimmed
    }
}

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push_str(&format!("{b:02X}"));
        }
    }
    out
}

const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn curl_get_string(url: &str) -> Result<String, String> {
    curl_get_string_with_referer(url, None)
}

fn curl_get_string_with_referer(url: &str, referer: Option<&str>) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsSL", "--max-time", "15", "-A", BROWSER_UA]);
    if let Some(ref_url) = referer {
        cmd.args(["-e", ref_url]);
    }
    cmd.arg(url);
    let out = cmd
        .output()
        .map_err(|e| format!("failed to run curl (install curl for Discover): {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "HTTP request failed: {}",
            stderr.trim().chars().take(160).collect::<String>()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn curl_download_file_with_progress(
    url: &str,
    dest: &Path,
    referer: Option<&str>,
    on_progress: &mut dyn FnMut(u64, u64),
) -> Result<(), String> {
    let hdr_path = dest.with_extension("hdr.tmp");
    let _ = fs::remove_file(&hdr_path);

    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsSL",
        "--connect-timeout",
        "15",
        "--speed-limit",
        "1024",
        "--speed-time",
        "25",
        "--max-time",
        "300",
        "-A",
        BROWSER_UA,
    ]);
    if let Some(ref_url) = referer {
        cmd.args(["-e", ref_url]);
    }
    cmd.arg("-D")
        .arg(&hdr_path)
        .arg("-o")
        .arg(dest)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to run curl: {e}"))?;

    let mut total_bytes: u64 = 0;
    loop {
        if total_bytes == 0
            && let Ok(hdr_raw) = fs::read_to_string(&hdr_path)
        {
            for line in hdr_raw.lines() {
                let lower = line.to_ascii_lowercase();
                if let Some(val) = lower.strip_prefix("content-length:")
                    && let Ok(n) = val.trim().parse::<u64>()
                {
                    total_bytes = n;
                }
            }
        }
        let downloaded = fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
        on_progress(downloaded, total_bytes);

        match child.try_wait() {
            Ok(Some(status)) => {
                let _ = fs::remove_file(&hdr_path);
                if status.success() {
                    let final_len = fs::metadata(dest).map(|m| m.len()).unwrap_or(downloaded);
                    on_progress(final_len, total_bytes.max(final_len));
                    return Ok(());
                }
                let mut err_msg = String::new();
                if let Some(mut se) = child.stderr.take() {
                    let _ = std::io::Read::read_to_string(&mut se, &mut err_msg);
                }
                let short = err_msg.trim().chars().take(140).collect::<String>();
                return Err(if short.is_empty() {
                    format!("download failed for `{url}`")
                } else {
                    format!("download failed: {short}")
                });
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(200)),
            Err(e) => {
                let _ = fs::remove_file(&hdr_path);
                return Err(format!("curl wait error: {e}"));
            }
        }
    }
}

fn curl_download_file_with_referer(
    url: &str,
    dest: &Path,
    referer: Option<&str>,
) -> Result<(), String> {
    curl_download_file_with_progress(url, dest, referer, &mut |_, _| {})
}

/// Imports a user-selected local wallpaper file (`.zip`, `.7z`, video, image, `.html`, or `.model3.json`).
pub fn import_local_wallpaper_file(src: &Path) -> Result<(PathBuf, String), String> {
    if !src.is_file() {
        return Err(format!("File not found: `{}`", src.display()));
    }
    if archive::is_supported_archive(src) {
        let extracted = archive::extract_wallpaper_archive(src)?;
        return Ok((extracted.wallpaper_dir, extracted.title));
    }

    let file_name = src
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "Invalid filename".to_string())?;
    let lower = file_name.to_ascii_lowercase();
    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("wallpaper");

    let (wp_type, is_image) = if lower.ends_with(".mp4")
        || lower.ends_with(".webm")
        || lower.ends_with(".mkv")
        || lower.ends_with(".mov")
        || lower.ends_with(".avi")
        || lower.ends_with(".ogv")
    {
        ("video", false)
    } else if lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
        || lower.ends_with(".gif")
        || lower.ends_with(".bmp")
    {
        ("video", true)
    } else if lower.ends_with(".html") || lower.ends_with(".htm") {
        ("web", false)
    } else if lower.ends_with(".model3.json") {
        ("live2d", false)
    } else {
        return Err(format!(
            "Unsupported file type `{file_name}`. Use video, image, .html, .model3.json, .zip, or .7z."
        ));
    };

    let dest_dir = downloads_dir().join(format!("local-{}", slugify(stem)));
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("failed to create `{}`: {e}", dest_dir.display()))?;

    let dest_file = dest_dir.join(file_name);
    fs::copy(src, &dest_file).map_err(|e| format!("failed to copy `{}`: {e}", src.display()))?;

    let preview_name = if is_image {
        Some(file_name.to_string())
    } else if wp_type == "video" {
        let prev_path = dest_dir.join("preview.jpg");
        let ok = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-ss", "0.5", "-i"])
            .arg(&dest_file)
            .args(["-frames:v", "1", "-vf", "scale=640:-1"])
            .arg(&prev_path)
            .status()
            .is_ok_and(|s| s.success() && prev_path.is_file());
        ok.then(|| "preview.jpg".to_string())
    } else {
        None
    };

    let project = json!({
        "title": stem,
        "type": wp_type,
        "file": file_name,
        "preview": preview_name,
        "description": format!("Imported locally from {file_name}"),
    });
    let proj_path = dest_dir.join("project.json");
    fs::write(
        &proj_path,
        serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("failed to write project.json: {e}"))?;

    Ok((dest_dir, stem.to_string()))
}

/// Fetches a page from Wallhaven, NASA Live Loops, or Wikimedia Commons.
pub fn fetch_external_source_linux(query: &Value) -> Value {
    let source = query
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("wallhaven");
    let search = query
        .get("search")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let category = query
        .get("category")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let sort = query
        .get("sort")
        .and_then(Value::as_str)
        .unwrap_or("toplist");
    let resolution = query
        .get("resolution")
        .and_then(Value::as_str)
        .unwrap_or("");
    let hide_anime = query
        .get("hideAnime")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let page = query
        .get("page")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1) as u32;

    let res = match source {
        "wallhaven" => fetch_wallhaven(search, sort, resolution, hide_anime, page),
        "moewalls" => fetch_moewalls(search, category, page),
        "motionbgs" => fetch_motionbgs(search, category, page),
        "nasa" => fetch_nasa(search, page),
        "wikimedia" => fetch_wikimedia(search, page),
        other => Err(format!("Unknown source `{other}`")),
    };

    match res {
        Ok((items, total_pages, total_count)) => json!({
            "source": source,
            "page": page,
            "totalPages": total_pages,
            "totalCount": total_count,
            "items": items,
            "error": Value::Null,
        }),
        Err(err) => json!({
            "source": source,
            "page": page,
            "totalPages": 1,
            "totalCount": 0,
            "items": [],
            "error": err,
        }),
    }
}

fn fetch_wallhaven(
    search: &str,
    sort: &str,
    resolution: &str,
    hide_anime: bool,
    page: u32,
) -> Result<(Vec<Value>, u32, u64), String> {
    let categories = if hide_anime { "101" } else { "111" };
    let sorting = match sort {
        "date_added" | "favorites" | "views" | "random" => sort,
        _ => "toplist",
    };
    let mut url = format!(
        "https://wallhaven.cc/api/v1/search?purity=100&categories={categories}&sorting={sorting}&page={page}"
    );
    if !search.is_empty() {
        url.push_str(&format!("&q={}", url_encode_query(search)));
    }
    if !resolution.is_empty() {
        url.push_str(&format!("&atleast={}", url_encode_query(resolution)));
    }

    let body = curl_get_string(&url)?;
    let root: Value =
        serde_json::from_str(&body).map_err(|e| format!("bad Wallhaven JSON: {e}"))?;
    let meta = root.get("meta");
    let total_pages = meta
        .and_then(|m| m.get("last_page"))
        .and_then(Value::as_u64)
        .unwrap_or(1) as u32;
    let total_count = meta
        .and_then(|m| m.get("total"))
        .and_then(Value::as_u64)
        .unwrap_or(0);

    let mut items = Vec::new();
    if let Some(arr) = root.get("data").and_then(Value::as_array) {
        for it in arr {
            let id_raw = it.get("id").and_then(Value::as_str).unwrap_or("");
            if id_raw.is_empty() {
                continue;
            }
            let preview_url = it
                .get("thumbs")
                .and_then(|t| t.get("large").or_else(|| t.get("original")))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let download_url = it
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let source_url = it
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let resolution_str = it
                .get("resolution")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            let file_size = it.get("file_size").and_then(Value::as_u64).unwrap_or(0);
            let category = it
                .get("category")
                .and_then(Value::as_str)
                .unwrap_or("general");

            items.push(json!({
                "id": format!("wh-{id_raw}"),
                "source": "wallhaven",
                "title": format!("Wallhaven #{id_raw}"),
                "description": format!("{category} wallpaper"),
                "previewUrl": preview_url,
                "downloadUrl": download_url,
                "sourceUrl": source_url,
                "author": "Wallhaven Artist",
                "license": "Wallhaven Artist",
                "wallpaperType": "Image",
                "resolution": resolution_str,
                "fileSizeBytes": file_size,
                "tags": [category],
                "installed": false,
            }));
        }
    }
    Ok((items, total_pages.max(1), total_count))
}

fn fetch_nasa(search: &str, page: u32) -> Result<(Vec<Value>, u32, u64), String> {
    let q = if search.is_empty() {
        "earth orbit"
    } else {
        search
    };
    let url = format!(
        "https://images-api.nasa.gov/search?media_type=video&page={page}&q={}",
        url_encode_query(q)
    );
    let body = curl_get_string(&url)?;
    let root: Value = serde_json::from_str(&body).map_err(|e| format!("bad NASA JSON: {e}"))?;
    let coll = root.get("collection");
    let total_hits = coll
        .and_then(|c| c.get("metadata"))
        .and_then(|m| m.get("total_hits"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let total_pages = total_hits.div_ceil(100).max(1) as u32;

    let mut items = Vec::new();
    if let Some(arr) = coll.and_then(|c| c.get("items")).and_then(Value::as_array) {
        for it in arr.iter().take(24) {
            let Some(data) = it
                .get("data")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
            else {
                continue;
            };
            let nasa_id = data.get("nasa_id").and_then(Value::as_str).unwrap_or("");
            if nasa_id.is_empty() {
                continue;
            }
            let title = data.get("title").and_then(Value::as_str).unwrap_or(nasa_id);
            let desc = data
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("Public Domain NASA video loop")
                .chars()
                .take(180)
                .collect::<String>();
            let preview_url = it
                .get("links")
                .and_then(Value::as_array)
                .and_then(|links| {
                    links
                        .iter()
                        .find(|l| l.get("render").and_then(Value::as_str) == Some("image"))
                        .and_then(|l| l.get("href"))
                        .and_then(Value::as_str)
                })
                .unwrap_or("")
                .to_string();
            let href = it
                .get("href")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();

            items.push(json!({
                "id": format!("nasa-{}", slugify(nasa_id)),
                "source": "nasa",
                "title": title,
                "description": desc,
                "previewUrl": preview_url,
                "downloadUrl": href,
                "sourceUrl": format!("https://images.nasa.gov/details/{nasa_id}"),
                "author": "NASA",
                "license": "Public Domain (NASA)",
                "wallpaperType": "Video",
                "resolution": "1080p",
                "fileSizeBytes": 0,
                "tags": ["space", "nasa"],
                "installed": false,
            }));
        }
    }
    Ok((items, total_pages, total_hits))
}

fn fetch_wikimedia(search: &str, page: u32) -> Result<(Vec<Value>, u32, u64), String> {
    let q = if search.is_empty() {
        "filetype:video timelapse nature"
    } else {
        search
    };
    let offset = (page.saturating_sub(1)) * 18;
    let url = format!(
        "https://commons.wikimedia.org/w/api.php?action=query&generator=search&gsrnamespace=6&gsrlimit=18&gsroffset={offset}&gsrsearch={}&prop=imageinfo&iiprop=url|size|mime&format=json",
        url_encode_query(q)
    );
    let body = curl_get_string(&url)?;
    let root: Value =
        serde_json::from_str(&body).map_err(|e| format!("bad Wikimedia JSON: {e}"))?;
    let mut items = Vec::new();
    if let Some(pages) = root
        .get("query")
        .and_then(|q| q.get("pages"))
        .and_then(Value::as_object)
    {
        for (pid, pval) in pages {
            let title = pval.get("title").and_then(Value::as_str).unwrap_or("");
            let Some(info) = pval
                .get("imageinfo")
                .and_then(Value::as_array)
                .and_then(|a| a.first())
            else {
                continue;
            };
            let dl = info.get("url").and_then(Value::as_str).unwrap_or("");
            if dl.is_empty() {
                continue;
            }
            let w = info.get("width").and_then(Value::as_u64).unwrap_or(0);
            let h = info.get("height").and_then(Value::as_u64).unwrap_or(0);
            let size = info.get("size").and_then(Value::as_u64).unwrap_or(0);
            let mime = info.get("mime").and_then(Value::as_str).unwrap_or("");
            let wp_type = if mime.starts_with("video/") {
                "Video"
            } else {
                "Image"
            };
            let src_url = info
                .get("descriptionurl")
                .and_then(Value::as_str)
                .unwrap_or(dl);
            items.push(json!({
                "id": format!("wm-{pid}"),
                "source": "wikimedia",
                "title": title.strip_prefix("File:").unwrap_or(title),
                "description": mime,
                "previewUrl": if wp_type == "Image" { dl } else { "" },
                "downloadUrl": dl,
                "sourceUrl": src_url,
                "author": "Wikimedia Commons",
                "license": "CC / Public Domain",
                "wallpaperType": wp_type,
                "resolution": (w > 0 && h > 0).then(|| format!("{w} x {h}")),
                "fileSizeBytes": size,
                "tags": ["wikimedia"],
                "installed": false,
            }));
        }
    }
    let count = items.len() as u64;
    Ok((items, page + 1, count))
}

fn fetch_moewalls(
    search: &str,
    category: &str,
    page: u32,
) -> Result<(Vec<Value>, u32, u64), String> {
    let cat = category
        .trim_matches('/')
        .strip_prefix("category/")
        .unwrap_or(category.trim_matches('/'));
    let url = if !search.is_empty() {
        if page <= 1 {
            format!("https://moewalls.com/?s={}", url_encode_query(search))
        } else {
            format!(
                "https://moewalls.com/page/{page}/?s={}",
                url_encode_query(search)
            )
        }
    } else if !cat.is_empty() {
        if page <= 1 {
            format!("https://moewalls.com/category/{cat}/")
        } else {
            format!("https://moewalls.com/category/{cat}/page/{page}/")
        }
    } else if page <= 1 {
        "https://moewalls.com/".to_string()
    } else {
        format!("https://moewalls.com/page/{page}/")
    };
    let html = curl_get_string_with_referer(&url, Some("https://moewalls.com/"))?;
    Ok(parse_moewalls_html(&html, page))
}

fn parse_moewalls_html(html: &str, page: u32) -> (Vec<Value>, u32, u64) {
    let mut items = Vec::new();
    let mut cursor = html;
    while let Some(art_pos) = cursor.find("<article ") {
        let rest = &cursor[art_pos..];
        let Some(end_art) = rest.find("</article>") else {
            break;
        };
        let block = &rest[..end_art];
        cursor = &rest[end_art + 10..];

        let class_str = extract_attr(block, "class").unwrap_or_default();
        let post_id = class_str
            .split_whitespace()
            .find_map(|tok| tok.strip_prefix("post-"))
            .filter(|s| s.chars().all(|c| c.is_ascii_digit()) && !s.is_empty())
            .unwrap_or("");

        let detail_url = extract_attr(block, "href")
            .filter(|h| h.starts_with("https://moewalls.com/") && !h.contains("/resolution/"))
            .unwrap_or_default();
        if detail_url.is_empty() {
            continue;
        }

        let slug = detail_url
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or("moewalls");
        let id = if post_id.is_empty() {
            format!("moewalls-{}", slugify(slug))
        } else {
            format!("moewalls-{post_id}")
        };

        let raw_title = extract_attr(block, "title")
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| slug.replace('-', " "));
        let title = html_unescape(&raw_title);

        let preview_url = extract_img_src(block).unwrap_or_default();
        if preview_url.is_empty() {
            continue;
        }

        let resolution = class_str
            .split_whitespace()
            .find_map(|tok| tok.strip_prefix("resolutions-"))
            .map(|r| r.replace('x', " x "));

        let mut tags: Vec<String> = Vec::new();
        for tok in class_str.split_whitespace() {
            if let Some(cat) = tok.strip_prefix("category-") {
                tags.push(cat.replace('-', " "));
            } else if let Some(t) = tok.strip_prefix("tag-")
                && tags.len() < 5
            {
                tags.push(t.replace('-', " "));
            }
        }
        if tags.is_empty() {
            tags.push("live wallpaper".to_string());
        }

        items.push(json!({
            "id": id,
            "source": "moewalls",
            "title": title,
            "previewUrl": preview_url,
            "downloadUrl": detail_url,
            "sourceUrl": detail_url,
            "author": "MoeWalls",
            "license": "Free Live Wallpaper",
            "wallpaperType": "Video",
            "resolution": resolution,
            "fileSizeBytes": 0,
            "tags": tags,
            "installed": false,
        }));
    }

    let mut max_page = page;
    let mut pg_cursor = html;
    while let Some(pos) = pg_cursor.find("/page/") {
        let rest = &pg_cursor[pos + 6..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(n) = digits.parse::<u32>() {
            max_page = max_page.max(n);
        }
        pg_cursor = rest;
    }
    if max_page == page && (html.contains("rel=\"next\"") || html.contains("next page-numbers")) {
        max_page = page + 1;
    }
    let count = items.len() as u64;
    let total_pages = if items.is_empty() {
        page
    } else {
        max_page.max(page)
    };
    (items, total_pages, count)
}

fn fetch_motionbgs(
    search: &str,
    category: &str,
    page: u32,
) -> Result<(Vec<Value>, u32, u64), String> {
    let cat = category.trim_matches('/');
    let url = if !search.is_empty() {
        format!(
            "https://motionbgs.com/search?q={}",
            url_encode_query(search)
        )
    } else if !cat.is_empty() {
        if page <= 1 {
            format!("https://motionbgs.com/{cat}/")
        } else {
            format!("https://motionbgs.com/{cat}/{page}/")
        }
    } else if page <= 1 {
        "https://motionbgs.com/".to_string()
    } else {
        format!("https://motionbgs.com/{page}/")
    };
    let html = curl_get_string_with_referer(&url, Some("https://motionbgs.com/"))?;
    Ok(parse_motionbgs_html(&html, search, page))
}

fn parse_motionbgs_html(html: &str, search: &str, page: u32) -> (Vec<Value>, u32, u64) {
    if let Some(gif_start) = html.find("<div class=gif-grid>") {
        let mut items = Vec::new();
        let chunk = &html[gif_start + 20..];
        let mut cursor = chunk;
        while let Some(pos) = cursor.find("<div><picture>") {
            let rest = &cursor[pos + 5..];
            let Some(end_div) = rest.find("</div>") else {
                break;
            };
            let card = &rest[..end_div];
            cursor = &rest[end_div + 6..];

            let href = extract_between(card, "class=gf_ttl href=", ">")
                .map(str::to_string)
                .or_else(|| extract_attr_loose(card, "href"))
                .unwrap_or_default()
                .trim_matches(|c| c == '"' || c == '\'')
                .to_string();
            if href.is_empty() {
                continue;
            }
            let detail_url = if href.starts_with("http") {
                href.clone()
            } else {
                format!("https://motionbgs.com{href}")
            };
            let img_src = extract_img_src_loose(card).unwrap_or_default();
            if img_src.is_empty() {
                continue;
            }
            let preview_url = if img_src.starts_with("http") {
                img_src.clone()
            } else {
                format!("https://motionbgs.com{img_src}")
            };
            let numeric_id = img_src
                .split("/media/")
                .nth(1)
                .and_then(|s| s.split('/').next())
                .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
                .unwrap_or("");
            let slug = href.trim_matches('/');
            let id = if numeric_id.is_empty() {
                format!("motionbgs-{}", slugify(slug))
            } else {
                format!("motionbgs-{numeric_id}")
            };
            let title = extract_between(card, "class=gf_ttl", "</a>")
                .and_then(|s| s.split_once('>').map(|(_, t)| t))
                .map(|t| html_unescape(t.trim()))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| slug.replace('-', " "));

            items.push(json!({
                "id": id,
                "source": "motionbgs",
                "title": title,
                "previewUrl": preview_url,
                "downloadUrl": detail_url,
                "sourceUrl": detail_url,
                "author": "MotionBGs",
                "license": "Free Animated Wallpaper",
                "wallpaperType": "Video",
                "resolution": "GIF / 4K",
                "fileSizeBytes": 0,
                "tags": ["gif", "motionbgs"],
                "installed": false,
            }));
        }
        let count = items.len() as u64;
        let total_pages = if items.is_empty() { page } else { page + 1 };
        return (items, total_pages, count);
    }

    let mut items = Vec::new();
    let Some(tmb_start) = html.find("<div class=tmb>") else {
        return (items, 1, 0);
    };
    let chunk = &html[tmb_start + 15..];
    let grid = chunk.find("</div>").map_or(chunk, |i| &chunk[..i]);

    let mut cursor = grid;
    while let Some(a_pos) = cursor.find("<a ") {
        let rest = &cursor[a_pos..];
        let Some(end_a) = rest.find("</a>") else {
            break;
        };
        let card = &rest[..end_a];
        cursor = &rest[end_a + 4..];

        let href = extract_attr_loose(card, "href").unwrap_or_default();
        if href.is_empty()
            || href.starts_with("/tag:")
            || href.starts_with("/page/")
            || href.starts_with("/search")
        {
            continue;
        }
        let detail_url = if href.starts_with("http") {
            href.clone()
        } else {
            format!("https://motionbgs.com{href}")
        };

        let img_src = extract_attr_loose(card, "src").unwrap_or_default();
        if img_src.is_empty() {
            continue;
        }
        let preview_url = if img_src.starts_with("http") {
            img_src.clone()
        } else {
            format!("https://motionbgs.com{img_src}")
        };

        let numeric_id = img_src
            .split("/media/")
            .nth(1)
            .and_then(|s| s.split('/').next())
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
            .unwrap_or("");
        let slug = href.trim_matches('/');
        let id = if numeric_id.is_empty() {
            format!("motionbgs-{}", slugify(slug))
        } else {
            format!("motionbgs-{numeric_id}")
        };

        let title = extract_between(card, "<span class=ttl>", "</span>")
            .map(str::to_string)
            .or_else(|| extract_attr_loose(card, "title"))
            .map(|t| html_unescape(t.trim()))
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| slug.replace('-', " "));

        let res_badge = extract_between(card, "<span class=frm>", "</span>")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        items.push(json!({
            "id": id,
            "source": "motionbgs",
            "title": title,
            "previewUrl": preview_url,
            "downloadUrl": detail_url,
            "sourceUrl": detail_url,
            "author": "MotionBGs",
            "license": "Free Animated Wallpaper",
            "wallpaperType": "Video",
            "resolution": res_badge,
            "fileSizeBytes": 0,
            "tags": ["live wallpaper", "motionbgs"],
            "installed": false,
        }));
    }

    let count = items.len() as u64;
    let total_pages = if !search.is_empty() {
        1
    } else if items.is_empty() {
        page
    } else {
        page + 1
    };
    (items, total_pages, count)
}

fn extract_attr(html: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let pos = html.find(&needle)?;
    let rest = &html[pos + needle.len()..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn extract_attr_loose(html: &str, name: &str) -> Option<String> {
    if let Some(q) = extract_attr(html, name) {
        return Some(q);
    }
    let needle = format!("{name}=");
    let mut cursor = html;
    while let Some(pos) = cursor.find(&needle) {
        let prev_ok = pos == 0
            || cursor[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_whitespace() || c == '<');
        let rest = &cursor[pos + needle.len()..];
        if prev_ok {
            if let Some(stripped) = rest.strip_prefix('\'') {
                let end = stripped.find('\'')?;
                return Some(stripped[..end].to_string());
            }
            let val: String = rest
                .chars()
                .take_while(|c| !c.is_ascii_whitespace() && *c != '>')
                .collect();
            if !val.is_empty() {
                return Some(val);
            }
        }
        cursor = rest;
    }
    None
}

fn extract_img_src(html: &str) -> Option<String> {
    let pos = html.find("<img ")?;
    let rest = &html[pos..];
    let end = rest.find('>')?;
    let tag = &rest[..end];
    extract_attr(tag, "data-src").or_else(|| extract_attr(tag, "src"))
}

fn extract_img_src_loose(html: &str) -> Option<String> {
    let pos = html.find("<img ")?;
    let rest = &html[pos..];
    let end = rest.find('>')?;
    let tag = &rest[..end];
    extract_attr_loose(tag, "data-src").or_else(|| extract_attr_loose(tag, "src"))
}

fn extract_between<'a>(haystack: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let s = haystack.find(start)? + start.len();
    let rest = &haystack[s..];
    let e = rest.find(end)?;
    Some(&rest[..e])
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Downloads an external Discover wallpaper into `$XDG_DATA_HOME/frame-rust/downloads/`.
pub fn download_external_wallpaper_linux(item: &Value) -> Result<(PathBuf, String), String> {
    download_external_wallpaper_linux_with_progress(item, |_, _, _, _| {})
}

/// Downloads an external Discover wallpaper with live byte progress callbacks.
pub fn download_external_wallpaper_linux_with_progress<F>(
    item: &Value,
    mut on_progress: F,
) -> Result<(PathBuf, String), String>
where
    F: FnMut(&str, u64, u64, &str),
{
    let id = item.get("id").and_then(Value::as_str).unwrap_or("item");
    let source = item
        .get("source")
        .and_then(Value::as_str)
        .unwrap_or("external");
    let title = item
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or(id)
        .to_string();
    let mut dl_url = item
        .get("downloadUrl")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if dl_url.is_empty() {
        return Err("Missing download URL".to_string());
    }

    let mut referer: Option<&'static str> = None;
    let mut forced_ext: Option<&'static str> = None;
    let mut fallback_url: Option<String> = None;

    on_progress("connecting", 0, 0, "Resolving download link…");

    // NASA items return a collection JSON manifest URL; pick the first MP4 asset inside it.
    if source == "nasa" && dl_url.ends_with(".json") {
        let manifest_raw = curl_get_string(&dl_url)?;
        let urls: Vec<String> = serde_json::from_str(&manifest_raw).unwrap_or_default();
        dl_url = urls
            .into_iter()
            .find(|u| u.ends_with("~orig.mp4") || u.ends_with("~large.mp4") || u.ends_with(".mp4"))
            .ok_or_else(|| "No MP4 video found in NASA manifest".to_string())?;
    } else if source == "moewalls" {
        referer = Some("https://moewalls.com/");
        let detail_html = curl_get_string_with_referer(&dl_url, referer)?;
        if let Some(pos) = detail_html.find("id=\"moe-download\"")
            && let Some(data_url) = extract_attr(&detail_html[pos..], "data-url")
            && !data_url.is_empty()
        {
            dl_url = format!("https://go.moewalls.com/download.php?video={data_url}");
            forced_ext = Some("mp4");
        } else if let Some(src) = detail_html
            .split('"')
            .find(|s| s.ends_with(".mp4") || s.ends_with(".webm"))
        {
            dl_url = if src.starts_with("http") {
                src.to_string()
            } else {
                format!("https://moewalls.com{src}")
            };
        } else {
            return Err("No downloadable video found on MoeWalls page".to_string());
        }
    } else if source == "motionbgs" {
        referer = Some("https://motionbgs.com/");
        let detail_html = curl_get_string_with_referer(&dl_url, referer)?;
        let dl_4k = detail_html.find("/dl/4k/").map(|pos| {
            let path: String = detail_html[pos..]
                .chars()
                .take_while(|c| !c.is_ascii_whitespace() && *c != '"' && *c != '\'' && *c != '>')
                .collect();
            format!("https://motionbgs.com{path}")
        });
        let dl_hd = detail_html.find("/dl/hd/").map(|pos| {
            let path: String = detail_html[pos..]
                .chars()
                .take_while(|c| !c.is_ascii_whitespace() && *c != '"' && *c != '\'' && *c != '>')
                .collect();
            format!("https://motionbgs.com{path}")
        });
        if let Some(u4k) = dl_4k {
            dl_url = u4k;
            fallback_url = dl_hd;
            forced_ext = Some("mp4");
        } else if let Some(uhd) = dl_hd {
            dl_url = uhd;
            forced_ext = Some("mp4");
        } else if let Some(pos) = detail_html.find("https://motionbgs.com/media/") {
            let media: String = detail_html[pos..]
                .chars()
                .take_while(|c| !c.is_ascii_whitespace() && *c != '"' && *c != '\'' && *c != '>')
                .collect();
            if media.ends_with(".mp4") || media.ends_with(".webm") {
                dl_url = media;
            } else {
                return Err("No video download link found on MotionBGs page".to_string());
            }
        } else {
            return Err("No video download link found on MotionBGs page".to_string());
        }
    }

    let ext = forced_ext.unwrap_or_else(|| {
        dl_url
            .split('?')
            .next()
            .and_then(|s| s.rsplit('.').next())
            .filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric()))
            .unwrap_or("jpg")
    });
    let is_image = matches!(
        ext.to_ascii_lowercase().as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp"
    );
    let file_name = format!("media.{ext}");
    let dest_dir = downloads_dir().join(slugify(id));
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("failed to create `{}`: {e}", dest_dir.display()))?;
    let dest_file = dest_dir.join(&file_name);

    on_progress("downloading", 0, 0, "Downloading wallpaper…");
    let dl_res = curl_download_file_with_progress(&dl_url, &dest_file, referer, &mut |dl, tot| {
        on_progress("downloading", dl, tot, "Downloading wallpaper…");
    });
    if let Err(err) = dl_res {
        if let Some(ref fb) = fallback_url {
            on_progress("downloading", 0, 0, "Retrying HD stream…");
            curl_download_file_with_progress(fb, &dest_file, referer, &mut |dl, tot| {
                on_progress("downloading", dl, tot, "Downloading wallpaper…");
            })?;
        } else {
            return Err(err);
        }
    }

    on_progress("saving", 0, 0, "Saving project metadata…");
    let preview_name = if is_image {
        Some(file_name.clone())
    } else if let Some(prev_url) = item.get("previewUrl").and_then(Value::as_str)
        && !prev_url.is_empty()
    {
        let prev_dest = dest_dir.join("preview.jpg");
        if curl_download_file_with_referer(prev_url, &prev_dest, referer).is_ok() {
            Some("preview.jpg".to_string())
        } else {
            None
        }
    } else {
        None
    };

    let project = json!({
        "title": title,
        "type": if is_image { "image" } else { "video" },
        "file": file_name,
        "preview": preview_name,
        "workshopid": id,
        "description": format!("Downloaded from {source}"),
    });
    fs::write(
        dest_dir.join("project.json"),
        serde_json::to_string_pretty(&project).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("failed to write project.json: {e}"))?;

    Ok((dest_dir, title))
}

/// Fetches public Steam Workshop Wallpaper Engine browse entries via `curl`.
pub fn fetch_workshop_linux(query: &Value) -> Value {
    let sort = query.get("sort").and_then(Value::as_str).unwrap_or("trend");
    let search = query.get("search").and_then(Value::as_str).unwrap_or("");
    let page = query
        .get("page")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .max(1) as u32;

    let url = format!(
        "https://steamcommunity.com/workshop/browse/?appid=431960&browsesort={}&searchtext={}&p={page}",
        url_encode_query(sort),
        url_encode_query(search)
    );
    match curl_get_string(&url) {
        Ok(html) => {
            let items = parse_workshop_html_minimal(&html);
            let total_count = items.len() as u64;
            json!({
                "page": page,
                "totalPages": if total_count > 0 { page + 1 } else { 1 },
                "totalCount": total_count,
                "items": items,
                "error": Value::Null,
            })
        }
        Err(err) => json!({
            "page": page,
            "totalPages": 1,
            "totalCount": 0,
            "items": [],
            "error": err,
        }),
    }
}

fn parse_workshop_html_minimal(html: &str) -> Vec<Value> {
    let mut items = Vec::new();
    let mut cursor = html;
    while let Some(pos) = cursor.find("data-publishedfileid=\"") {
        let rest = &cursor[pos + 22..];
        let Some(end_id) = rest.find('"') else {
            break;
        };
        let id = &rest[..end_id];
        let chunk = &rest[..rest.len().min(3200)];
        let preview_url = chunk
            .find("workshopItemPreviewImage")
            .and_then(|i| {
                let s = &chunk[i..];
                s.find("src=\"").map(|src_pos| &s[src_pos + 5..])
            })
            .and_then(|s| s.find('"').map(|e| &s[..e]))
            .unwrap_or("")
            .to_string();
        let title = chunk
            .find("workshopItemTitle")
            .and_then(|i| {
                let s = &chunk[i..];
                s.find('>').map(|gt| &s[gt + 1..])
            })
            .and_then(|s| s.find('<').map(|lt| s[..lt].trim()))
            .unwrap_or(id)
            .to_string();
        if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
            items.push(json!({
                "id": id,
                "title": title,
                "description": "Steam Workshop item (AppID 431960)",
                "previewUrl": preview_url,
                "fileSizeBytes": 0,
                "subscriptions": 0,
                "wallpaperType": "Scene",
                "resolution": Value::Null,
                "tags": [],
                "installed": false,
            }));
        }
        cursor = &rest[end_id..];
        if items.len() >= 30 {
            break;
        }
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_moewalls_article_cards() {
        let html = r#"
<article class="entry-tpl-grid post-21967 post category-anime tag-gothic resolutions-1920x1080">
  <a title="Skeleton Anime Girl Live Wallpaper" class="g1-frame" href="https://moewalls.com/anime/skeleton-anime-girl-live-wallpaper/">
    <img src="https://moewalls.com/wp-content/uploads/2026/12/skeleton-thumb.jpg" />
  </a>
</article>
<a href="https://moewalls.com/page/5/?s=anime">5</a>
"#;
        let (items, total_pages, count) = parse_moewalls_html(html, 1);
        assert_eq!(count, 1);
        assert_eq!(total_pages, 5);
        assert_eq!(items[0]["id"], "moewalls-21967");
        assert_eq!(items[0]["source"], "moewalls");
        assert_eq!(items[0]["title"], "Skeleton Anime Girl Live Wallpaper");
        assert_eq!(items[0]["resolution"], "1920 x 1080");
        assert_eq!(items[0]["wallpaperType"], "Video");

        let cat_html = r#"
<article class="entry-tpl-grid post-21968 post category-animal resolutions-1920x1080">
  <a title="Meowy Christmas" class="g1-frame" href="https://moewalls.com/animal/meowy-christmas/">
    <img src="https://moewalls.com/wp-content/uploads/2026/12/meowy.jpg" />
  </a>
</article>
<a href="https://moewalls.com/category/animal/page/7/">7</a>
"#;
        let (_cat_items, cat_pages, cat_count) = parse_moewalls_html(cat_html, 1);
        assert_eq!(cat_count, 1);
        assert_eq!(cat_pages, 7);
    }

    #[test]
    fn parses_motionbgs_tmb_cards() {
        let html = r#"
<div class=tmb><a title="Chasing the Summer Breeze live wallpaper" href=/chasing-the-summer-breeze><figure><picture><img height=205 src=/i/c/364x205/media/10670/chasing.3840x2160.jpg width=364></picture></figure><span class=ttl>Chasing the Summer Breeze</span><span class=frm> 4K </span></a></div>
"#;
        let (items, total_pages, count) = parse_motionbgs_html(html, "anime", 1);
        assert_eq!(count, 1);
        assert_eq!(total_pages, 1);
        assert_eq!(items[0]["id"], "motionbgs-10670");
        assert_eq!(items[0]["source"], "motionbgs");
        assert_eq!(items[0]["title"], "Chasing the Summer Breeze");
        assert_eq!(
            items[0]["previewUrl"],
            "https://motionbgs.com/i/c/364x205/media/10670/chasing.3840x2160.jpg"
        );
        assert_eq!(
            items[0]["downloadUrl"],
            "https://motionbgs.com/chasing-the-summer-breeze"
        );
        assert_eq!(items[0]["resolution"], "4K");
    }

    #[test]
    #[ignore]
    fn live_fetch_and_download_moewalls_and_motionbgs() {
        for src in ["moewalls", "motionbgs"] {
            let res = fetch_external_source_linux(&json!({
                "source": src,
                "search": "anime",
                "page": 1
            }));
            assert_eq!(
                res["error"],
                Value::Null,
                "{src} fetch error: {}",
                res["error"]
            );
            let items = res["items"].as_array().expect("items array");
            assert!(!items.is_empty(), "{src} returned 0 items");
            let first = &items[0];
            println!("{src} first item: {} -> {}", first["id"], first["title"]);

            let (dir, title) = download_external_wallpaper_linux(first)
                .unwrap_or_else(|e| panic!("{src} download failed: {e}"));
            let proj_raw = fs::read_to_string(dir.join("project.json")).expect("project.json");
            let proj: Value = serde_json::from_str(&proj_raw).expect("valid json");
            assert_eq!(proj["type"], "video");
            let media = dir.join(proj["file"].as_str().unwrap());
            let media_len = fs::metadata(&media).unwrap().len();
            assert!(
                media_len > 100_000,
                "{src} downloaded file too small: {media_len}"
            );
            println!(
                "{src} downloaded OK: title={title:?}, file={} ({media_len} bytes), preview={}",
                proj["file"], proj["preview"]
            );
            let _ = fs::remove_dir_all(&dir);
        }

        // Verify category endpoints from both providers.
        let mw_cat = fetch_external_source_linux(&json!({
            "source": "moewalls",
            "category": "vehicle",
            "page": 1
        }));
        assert_eq!(mw_cat["error"], Value::Null);
        assert!(
            !mw_cat["items"].as_array().unwrap().is_empty(),
            "moewalls vehicle category empty"
        );

        for cat in ["4k", "tag:anime", "gifs"] {
            let mb_cat = fetch_external_source_linux(&json!({
                "source": "motionbgs",
                "category": cat,
                "page": 1
            }));
            assert_eq!(mb_cat["error"], Value::Null);
            assert!(
                !mb_cat["items"].as_array().unwrap().is_empty(),
                "motionbgs {cat} category empty"
            );
        }
    }
}
