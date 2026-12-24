// Troca de artes (capa, hero e logo) via SteamGridDB, URL ou arquivo local
use serde_json::{json, Map, Value};
use std::{fs, path::{Path, PathBuf}, time::Duration};

const SGDB_API: &str = "https://www.steamgriddb.com/api/v2";

fn cofre() -> Result<keyring::Entry, String> {
    keyring::Entry::new("biblioteca-jogos", "steamgriddb").map_err(|e| e.to_string())
}

fn chave_sgdb() -> Option<String> {
    cofre().ok()?.get_password().ok().filter(|s| !s.trim().is_empty())
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn erro(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(401, _) => "Chave da SteamGridDB inválida ou revogada".into(),
        ureq::Error::Status(404, _) => "Nada encontrado na SteamGridDB".into(),
        ureq::Error::Status(c, r) => format!("HTTP {c}: {}", r.into_string().unwrap_or_default().chars().take(120).collect::<String>()),
        e => e.to_string(),
    }
}

fn sgdb_get(path: &str) -> Result<Value, String> {
    let key = chave_sgdb().ok_or("Configure sua chave da SteamGridDB em ⚙ > Conta")?;
    ureq::get(&format!("{SGDB_API}{path}"))
        .set("Authorization", &format!("Bearer {key}"))
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(erro)?
        .into_json()
        .map_err(|e| e.to_string())
}

fn appdata() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default())
}

fn artes_arq() -> PathBuf {
    appdata().join("biblioteca-jogos-artes.json")
}

fn pasta_custom() -> PathBuf {
    appdata().join("biblioteca-jogos-artes")
}

fn ler_mapa() -> Map<String, Value> {
    fs::read_to_string(artes_arq())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn gravar_mapa(m: &Map<String, Value>) -> Result<(), String> {
    fs::write(artes_arq(), Value::Object(m.clone()).to_string()).map_err(|e| e.to_string())
}

fn slug(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

// Serve arquivos locais copiados para %APPDATA%\biblioteca-jogos-artes via protocolo capa://
pub fn ler_custom(nome: &str) -> Option<Vec<u8>> {
    if nome.contains('/') || nome.contains('\\') || nome.contains("..") {
        return None;
    }
    fs::read(pasta_custom().join(nome)).ok()
}

#[tauri::command]
pub fn sgdb_status() -> bool {
    chave_sgdb().is_some()
}

#[tauri::command]
pub fn sgdb_salvar(chave: String) -> Result<(), String> {
    let c = chave.trim();
    if c.is_empty() {
        return match cofre()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    cofre()?.set_password(c).map_err(|e| format!("Não consegui salvar a chave: {e}"))
}

#[tauri::command(async)]
pub fn sgdb_buscar_jogos(nome: String) -> Result<Vec<Value>, String> {
    let n = nome.trim();
    if n.is_empty() {
        return Ok(vec![]);
    }
    let j = sgdb_get(&format!("/search/autocomplete/{}", encode(n)))?;
    Ok(j["data"]
        .as_array()
        .into_iter()
        .flatten()
        .take(10)
        .map(|g| json!({ "id": g["id"], "name": g["name"], "release_date": g["release_date"] }))
        .collect())
}

#[tauri::command(async)]
pub fn sgdb_buscar_artes(sgdb_id: u64, tipo: String) -> Result<Vec<Value>, String> {
    let path = match tipo.as_str() {
        "capa" => format!("/grids/game/{sgdb_id}?dimensions=600x900&limit=24"),
        "hero" => format!("/heroes/game/{sgdb_id}?limit=24"),
        "logo" => format!("/logos/game/{sgdb_id}?limit=24"),
        _ => return Err("Tipo de arte inválido".into()),
    };
    let j = sgdb_get(&path)?;
    Ok(j["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            Some(json!({
                "url": i["url"].as_str()?,
                "thumb": i["thumb"].as_str().unwrap_or(i["url"].as_str()?),
                "width": i["width"],
                "height": i["height"]
            }))
        })
        .collect())
}

#[tauri::command]
pub fn artes_personalizadas() -> Value {
    Value::Object(ler_mapa())
}

#[tauri::command]
pub fn arte_definir(chave: String, tipo: String, url: String) -> Result<String, String> {
    if !matches!(tipo.as_str(), "capa" | "hero" | "logo") {
        return Err("Tipo de arte inválido".into());
    }
    let limpo = url.trim().trim_matches('"').to_string();
    let mut m = ler_mapa();

    if limpo.is_empty() {
        if let Some(obj) = m.get_mut(&chave).and_then(|v| v.as_object_mut()) {
            obj.remove(&tipo);
            if obj.is_empty() {
                m.remove(&chave);
            }
        }
        gravar_mapa(&m)?;
        return Ok(String::new());
    }

    let final_url = if limpo.starts_with("http://") || limpo.starts_with("https://") {
        limpo
    } else {
        let p = Path::new(&limpo);
        if !p.is_file() {
            return Err("Arquivo local não encontrado".into());
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("png").to_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
            return Err("Formato não suportado (use png, jpg, webp ou gif)".into());
        }
        let dir = pasta_custom();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let nome = format!("{}_{}.{}", slug(&chave), tipo, ext);
        fs::copy(p, dir.join(&nome)).map_err(|e| e.to_string())?;
        format!("http://capa.localhost/custom/{nome}")
    };

    let entry = m.entry(chave).or_insert_with(|| json!({}));
    if let Some(obj) = entry.as_object_mut() {
        obj.insert(tipo, Value::String(final_url.clone()));
    }
    gravar_mapa(&m)?;
    Ok(final_url)
}

#[tauri::command]
pub fn arte_limpar(chave: String) -> Result<(), String> {
    let mut m = ler_mapa();
    m.remove(&chave);
    gravar_mapa(&m)
}
