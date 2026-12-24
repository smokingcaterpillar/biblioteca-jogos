use crate::{abrir_uri, api, credenciais, disco, listar_jogos, Jogo};
use serde_json::{json, Value};
use std::{fs, path::{Path, PathBuf}, process::Command, time::{Duration, SystemTime, UNIX_EPOCH}};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

fn novo(launcher: &'static str, id: &str, nome: String, p: &Path, alvo: String) -> Jogo {
    Jogo { chave: format!("{}:{id}", launcher.to_lowercase()), nome, launcher, appid: None, minutos: None, instalado: true, bytes: None, disco: disco(p), ultimo: 0, pasta: p.to_string_lossy().into(), alvo, ..Default::default() }
}
fn ler(p: &Path) -> Option<Value> { serde_json::from_str(&fs::read_to_string(p).ok()?).ok() }
fn itens(p: &Path) -> impl Iterator<Item = PathBuf> { fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()) }

// Acha jogos da Epic (.egstore) e da GOG (goggame-*.info) direto nas pastas
pub fn varrer(ja: &[Jogo]) -> Vec<Jogo> {
    let norm = |s: &str| s.replace('/', "\\").to_lowercase();
    let mut v = vec![];
    for d in sysinfo::Disks::new_with_refreshed_list().iter() {
        for base in ["Epic Games", "Program Files/Epic Games", "GOG Games", "Program Files (x86)/GOG Galaxy/Games", "Games", "Jogos", ""] {
            for p in itens(&d.mount_point().join(base)) {
                if ja.iter().any(|j| norm(&j.pasta) == norm(&p.to_string_lossy())) { continue; }
                let nome = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if let Some(app) = itens(&p.join(".egstore")).filter(|f| f.extension().is_some_and(|e| e == "mancpn")).find_map(|f| ler(&f)?["AppName"].as_str().map(String::from)) {
                    v.push(novo("Epic", &app, nome, &p, format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true")));
                } else if let Some(i) = itens(&p).filter(|f| { let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned(); n.starts_with("goggame-") && n.ends_with(".info") }).find_map(|f| ler(&f)) {
                    let exe = i["playTasks"].as_array().and_then(|t| t.iter().find(|x| x["isPrimary"] == true)).and_then(|x| x["path"].as_str());
                    if let Some(exe) = exe {
                        v.push(novo("GOG", i["gameId"].as_str().unwrap_or(&nome), i["name"].as_str().unwrap_or(&nome).into(), &p, p.join(exe).to_string_lossy().into()));
                    }
                }
            }
        }
    }
    v
}

fn arquivo() -> PathBuf { PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("biblioteca-jogos-sessoes.json") }

#[tauri::command]
pub fn sessoes() -> Value { ler(&arquivo()).unwrap_or(json!({})) }

// Conta 1 minuto por jogo (fora da Steam) que esteja aberto
pub fn vigiar() {
    std::thread::spawn(|| {
        let mut sys = sysinfo::System::new();
        let mut jogos = vec![];
        for n in 0u64.. {
            if n % 10 == 0 { jogos = listar_jogos().into_iter().filter(|j| j.launcher != "Steam" && !j.pasta.is_empty()).collect(); }
            std::thread::sleep(Duration::from_secs(60));
            sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
            let mut t = sessoes();
            let agora = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            for j in &jogos {
                if sys.processes().values().any(|p| p.exe().is_some_and(|e| e.starts_with(&j.pasta))) {
                    t[&j.chave] = json!({ "m": t[&j.chave]["m"].as_u64().unwrap_or(0) + 1, "u": agora });
                }
            }
            let _ = fs::write(arquivo(), t.to_string());
        }
    });
}

#[tauri::command(async)]
pub fn detalhe(id: u32) -> Value {
    api(format!("https://store.steampowered.com/api/appdetails?appids={id}&l=brazilian")).map_or(Value::Null, |j| j[id.to_string()]["data"].clone())
}

#[tauri::command(async)]
pub fn promocoes() -> Vec<Value> {
    let mut v = vec![];
    let item = |id: u64, nome: &Value, p: &Value, desejado: bool| json!({ "id": id, "nome": nome, "desconto": p["discount_percent"], "preco": p["final_price"].as_u64().or(p["final"].as_u64()), "desejado": desejado });
    if let Ok(c) = credenciais(&"0".repeat(32)) {
        let sid = c.split("steamid=").nth(1).unwrap_or("");
        let w = api(format!("https://api.steampowered.com/IWishlistService/GetWishlist/v1/?steamid={sid}")).unwrap_or_default();
        let ids: Vec<String> = w["response"]["items"].as_array().into_iter().flatten().filter_map(|i| i["appid"].as_u64()).map(|i| i.to_string()).collect();
        for lote in ids.chunks(100) {
            let r = api(format!("https://store.steampowered.com/api/appdetails?appids={}&filters=price_overview&cc=br", lote.join(","))).unwrap_or_default();
            for id in lote {
                let p = &r[id]["data"]["price_overview"];
                if p["discount_percent"].as_u64().unwrap_or(0) > 0 && v.len() < 30 {
                    let d = detalhe(id.parse().unwrap_or(0));
                    v.push(item(id.parse().unwrap_or(0), &d["name"], p, true));
                }
            }
        }
    }
    let f = api("https://store.steampowered.com/api/featuredcategories?cc=br&l=brazilian".into()).unwrap_or_default();
    for i in f["specials"]["items"].as_array().into_iter().flatten() { v.push(item(i["id"].as_u64().unwrap_or(0), &i["name"], i, false)); }
    v
}

// Tamanho da pasta de um jogo manual (sobe pastas como bin/Win64 até a raiz do jogo)
#[tauri::command(async)]
pub fn medir_jogo(caminho: String) -> Result<Value, String> {
    let exe = Path::new(caminho.trim().trim_matches('"'));
    if !exe.is_file() { return Err("Arquivo .exe não encontrado".into()); }
    let mut raiz = exe.parent().ok_or("pasta inválida")?.to_path_buf();
    let generica = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase())
        .is_some_and(|n| matches!(n.as_str(), "bin" | "bin64" | "bin32" | "binaries" | "win64" | "win32" | "x64" | "x86" | "shipping" | "retail"));
    while generica(&raiz) { match raiz.parent() { Some(p) if p.parent().is_some() => raiz = p.to_path_buf(), _ => break } }
    fn soma(p: &Path) -> u64 {
        fs::read_dir(p).into_iter().flatten().flatten().map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => soma(&e.path()),
            Ok(t) if t.is_file() => e.metadata().map_or(0, |m| m.len()),
            _ => 0,
        }).sum()
    }
    // Nunca soma um disco inteiro
    let bytes = if raiz.parent().is_none() { fs::metadata(exe).map_or(0, |m| m.len()) } else { soma(&raiz) };
    Ok(json!({ "bytes": bytes, "pasta": raiz.to_string_lossy() }))
}

#[tauri::command]
pub fn abrir_pasta(pasta: String) -> Result<(), String> {
    if !Path::new(&pasta).is_dir() { return Err("Pasta não encontrada".into()); }
    Command::new("explorer").arg(pasta.replace('/', "\\")).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn tela_cheia(window: tauri::Window) { let _ = window.set_fullscreen(!window.is_fullscreen().unwrap_or(false)); }

#[tauri::command]
pub fn iniciar_com_windows(ligar: bool) -> Result<(), String> {
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run").map_err(|e| e.to_string())?;
    if ligar {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        k.set_value("BibliotecaJogos", &format!("\"{}\" --bandeja", exe.display())).map_err(|e| e.to_string())
    } else { let _ = k.delete_value("BibliotecaJogos"); let _ = abrir_uri; Ok(()) }
}
