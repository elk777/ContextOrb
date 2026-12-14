use crate::models::SkinPack;
use crate::store::config_dir;
use base64::Engine;
use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Deserialize)]
struct PetManifest {
    id: Option<String>,
    name: Option<String>,
    mode: Option<String>,
    spritesheet: Option<String>,
    grid: Option<PetGrid>,
    states: Option<PetStateFiles>,
}

#[derive(Debug, Deserialize)]
struct PetGrid {
    cols: Option<u32>,
    rows: Option<u32>,
    fps: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct PetStateFiles {
    healthy: Option<String>,
    sleepy: Option<String>,
    dizzy: Option<String>,
}

fn file_to_data_url(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("webp")
        .to_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        _ => "image/webp",
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:{mime};base64,{encoded}"))
}

pub fn list_skins() -> Vec<SkinPack> {
    let mut skins = vec![
        SkinPack {
            id: "elk-official".into(),
            name: "官方小麋鹿 (三态发光)".into(),
            mode: "states".into(),
            builtin: true,
            healthy_src: Some("/skins/elk-official/healthy.webp".into()),
            sleepy_src: Some("/skins/elk-official/sleepy.webp".into()),
            dizzy_src: Some("/skins/elk-official/dizzy.webp".into()),
            spritesheet_src: None,
            grid_cols: None,
            grid_rows: None,
            fps: None,
        },
        SkinPack {
            id: "elk-spritesheet".into(),
            name: "小麋鹿 4×4 精灵图".into(),
            mode: "spritesheet".into(),
            builtin: true,
            healthy_src: None,
            sleepy_src: None,
            dizzy_src: None,
            spritesheet_src: Some("/skins/elk-official/spritesheet.webp".into()),
            grid_cols: Some(4),
            grid_rows: Some(4),
            fps: Some(4),
        },
        SkinPack {
            id: "cyber-cat".into(),
            name: "赛博像素橘猫".into(),
            mode: "states".into(),
            builtin: true,
            healthy_src: Some("/skins/cyber-cat/healthy.webp".into()),
            sleepy_src: Some("/skins/cyber-cat/sleepy.webp".into()),
            dizzy_src: Some("/skins/cyber-cat/dizzy.webp".into()),
            spritesheet_src: None,
            grid_cols: None,
            grid_rows: None,
            fps: None,
        },
    ];

    let custom_dir = config_dir().join("skins");
    if let Ok(entries) = fs::read_dir(custom_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Some(pack) = load_custom_skin_dir(&p) {
                    skins.push(pack);
                }
            }
        }
    }

    skins
}

fn load_custom_skin_dir(dir: &Path) -> Option<SkinPack> {
    let manifest_path = dir.join("pet.json");
    let raw = fs::read_to_string(&manifest_path).ok()?;
    let m: PetManifest = serde_json::from_str(&raw).ok()?;
    let fallback_id = dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("custom-pet")
        .to_string();
    let id = m.id.unwrap_or(fallback_id.clone());
    let name = m.name.unwrap_or(fallback_id);

    if let Some(sheet) = m.spritesheet {
        let src = file_to_data_url(&dir.join(sheet))?;
        let grid = m.grid;
        return Some(SkinPack {
            id,
            name,
            mode: m.mode.unwrap_or_else(|| "spritesheet".into()),
            builtin: false,
            healthy_src: None,
            sleepy_src: None,
            dizzy_src: None,
            spritesheet_src: Some(src),
            grid_cols: Some(grid.as_ref().and_then(|g| g.cols).unwrap_or(8)),
            grid_rows: Some(grid.as_ref().and_then(|g| g.rows).unwrap_or(9)),
            fps: Some(grid.as_ref().and_then(|g| g.fps).unwrap_or(6)),
        });
    }

    let states = m.states?;
    let healthy_src = states.healthy.and_then(|f| file_to_data_url(&dir.join(f)));
    let sleepy_src = states.sleepy.and_then(|f| file_to_data_url(&dir.join(f)));
    let dizzy_src = states.dizzy.and_then(|f| file_to_data_url(&dir.join(f)));

    Some(SkinPack {
        id,
        name,
        mode: "states".into(),
        builtin: false,
        healthy_src,
        sleepy_src,
        dizzy_src,
        spritesheet_src: None,
        grid_cols: None,
        grid_rows: None,
        fps: None,
    })
}

pub fn import_skin_folder(source_dir: &str) -> Result<SkinPack, String> {
    let src = Path::new(source_dir);
    let manifest_path = src.join("pet.json");
    if !manifest_path.exists() {
        return Err("所选目录缺少 pet.json 皮肤配置文件".into());
    }
    let folder_name = src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "无效的皮肤目录名".to_string())?;
    let dest = config_dir().join("skins").join(folder_name);
    fs::create_dir_all(&dest).map_err(|e| e.to_string())?;

    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Some(name) = p.file_name() {
                fs::copy(&p, dest.join(name)).map_err(|e| e.to_string())?;
            }
        }
    }

    load_custom_skin_dir(&dest).ok_or_else(|| "皮肤包解析失败，请检查 pet.json 与图片路径".into())
}
