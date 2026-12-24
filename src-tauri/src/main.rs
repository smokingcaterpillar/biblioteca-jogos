#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod extras;
mod contas;
mod artes;
use tauri::{menu::{Menu, MenuItem}, tray::TrayIconBuilder, Manager};
use serde::Serialize;
use serde_json::Value;
use std::{collections::HashMap, fs, path::{Path, PathBuf}, process::Command, time::Duration};
use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};

#[derive(Serialize, Default)]
struct Jogo { chave: String, nome: String, launcher: &'static str, appid: Option<u32>, minutos: Option<u32>, instalado: bool, bytes: Option<u64>, disco: String, ultimo: u32, pasta: String, #[serde(skip)] alvo: String,
    // Jogos das contas Epic/GOG: imagens por URL, detalhes e link para instalar
    capa: Option<String>, hero: Option<String>, logo: Option<String>, dev: Option<Vec<String>>, lancamento: Option<String>, instalar: Option<String>,
    // Id do catálogo da Epic: liga o jogo instalado ao da conta
    catalogo: Option<String> }

// Horas que a própria Steam guarda no PC (não precisa de chave de API)
fn horas_steam(steam: &Path) -> HashMap<u32, (u32, u32)> {
    let mut m = HashMap::new();
    let Ok(users) = fs::read_dir(steam.join("userdata")) else { return m };
    for u in users.flatten() {
        let Ok(t) = fs::read_to_string(u.path().join("config/localconfig.vdf")) else { continue };
        let (mut pilha, mut chave) = (Vec::<String>::new(), String::new());
        for l in t.lines().map(str::trim) {
            if l == "{" { pilha.push(chave.clone()); continue; }
            if l == "}" { pilha.pop(); continue; }
            let p: Vec<&str> = l.split('"').collect();
            if p.len() >= 2 { chave = p[1].to_string(); }
            let n = pilha.len();
            if p.len() >= 4 && (p[1] == "Playtime" || p[1] == "LastPlayed") && n >= 2 && pilha[n - 2].eq_ignore_ascii_case("apps") {
                if let (Ok(id), Ok(min)) = (pilha[n - 1].parse::<u32>(), p[3].parse::<u32>()) {
                    let e = m.entry(id).or_insert((0, 0));
                    if p[1] == "Playtime" { e.0 = e.0.max(min) } else { e.1 = e.1.max(min) }
                }
            }
        }
    }
    m
}

fn steam() -> Vec<Jogo> {
    let Ok(dir) = steamlocate::SteamDir::locate() else { return vec![] };
    let horas = horas_steam(dir.path());
    let Ok(libs) = dir.libraries() else { return vec![] };
    let mut v = vec![];
    for lib in libs.flatten() {
        for app in lib.apps().flatten() {
            let id = app.app_id;
            if id == 228980 { continue; }
            v.push(Jogo { chave: format!("steam:{id}"), nome: app.name.clone().unwrap_or_else(|| app.install_dir.clone()), launcher: "Steam", appid: Some(id), minutos: horas.get(&id).map(|h| h.0), instalado: true, bytes: app.size_on_disk, disco: disco(lib.path()), ultimo: horas.get(&id).map_or(0, |h| h.1), pasta: lib.resolve_app_dir(&app).to_string_lossy().into(), alvo: format!("steam://rungameid/{id}"), ..Default::default() });
        }
    }
    v
}

fn epic() -> Vec<Jogo> {
    let dados = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\WOW6432Node\\Epic Games\\EpicGamesLauncher")
        .and_then(|k| k.get_value::<String, _>("AppDataPath")).map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("C:\\ProgramData\\Epic\\EpicGamesLauncher\\Data"));
    let mut v: Vec<Jogo> = fs::read_dir(dados.join("Manifests")).into_iter().flatten().flatten().filter_map(|a| {
        let j: Value = serde_json::from_str(fs::read_to_string(a.path()).ok()?.trim_start_matches('\u{feff}')).ok()?;
        let app = j["AppName"].as_str()?;
        if j["AppCategories"].as_array().is_some_and(|c| c.iter().any(|x| x == "addons" || x == "engines" || x == "plugins")) { return None; }
        Some(Jogo { chave: format!("epic:{app}"), nome: j["DisplayName"].as_str()?.into(), launcher: "Epic", appid: None, minutos: None, instalado: true, bytes: j["InstallSize"].as_u64(), disco: disco(Path::new(j["InstallLocation"].as_str().unwrap_or(""))), ultimo: 0, pasta: j["InstallLocation"].as_str().unwrap_or("").into(), alvo: format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"), catalogo: j["CatalogItemId"].as_str().map(String::from), ..Default::default() })
    }).collect();
    // Lista de instalados do próprio launcher: cobre jogos sem manifesto
    let dat = PathBuf::from(std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into())).join("Epic\\UnrealEngineLauncher\\LauncherInstalled.dat");
    if let Some(j) = fs::read_to_string(dat).ok().and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()) {
        for i in j["InstallationList"].as_array().into_iter().flatten() {
            let (Some(app), Some(loc)) = (i["AppName"].as_str(), i["InstallLocation"].as_str()) else { continue };
            let p = Path::new(loc);
            if i["NamespaceId"] == "ue" || !p.is_dir() || v.iter().any(|x| x.chave == format!("epic:{app}")) { continue; }
            let nome = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| app.into());
            v.push(Jogo { chave: format!("epic:{app}"), nome, launcher: "Epic", instalado: true, disco: disco(p), pasta: loc.into(), alvo: format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"), ..Default::default() });
        }
    }
    v
}

fn gog() -> Vec<Jogo> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Some(k) = ["SOFTWARE\\WOW6432Node\\GOG.com\\Games", "SOFTWARE\\GOG.com\\Games"].iter().find_map(|p| hklm.open_subkey(p).ok()) else { return vec![] };
    k.enum_keys().flatten().filter_map(|id| {
        let g = k.open_subkey(&id).ok()?;
        if !g.get_value::<String, _>("dependsOn").unwrap_or_default().is_empty() { return None; }
        let exe: String = g.get_value("exe").ok()?;
        Some(Jogo { chave: format!("gog:{id}"), nome: g.get_value("gameName").ok()?, launcher: "GOG", appid: None, minutos: None, instalado: true, bytes: None, disco: disco(Path::new(&exe)), ultimo: 0, pasta: Path::new(&exe).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(), alvo: exe, ..Default::default() })
    }).collect()
}

fn disco(p: &Path) -> String { p.to_string_lossy().chars().take(2).collect::<String>().to_uppercase() }

#[derive(Serialize)]
struct Disco { letra: String, total: u64, livre: u64 }

#[tauri::command(async)]
fn discos() -> Vec<Disco> {
    sysinfo::Disks::new_with_refreshed_list().iter().map(|d| Disco { letra: disco(d.mount_point()), total: d.total_space(), livre: d.available_space() }).collect()
}

#[tauri::command(async)]
fn listar_jogos() -> Vec<Jogo> { let mut v = steam(); v.extend(epic()); v.extend(gog()); let e = extras::varrer(&v); v.extend(e); v }

fn abrir_uri(u: &str) -> Result<(), String> {
    Command::new("rundll32").args(["url.dll,FileProtocolHandler", u]).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn jogar(chave: String) -> Result<(), String> {
    let j = listar_jogos().into_iter().find(|j| j.chave == chave).ok_or("jogo não encontrado")?;
    if j.launcher != "GOG" { return abrir_uri(&j.alvo); }
    let exe = PathBuf::from(&j.alvo);
    Command::new(&exe).current_dir(exe.parent().ok_or("pasta inválida")?).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn abrir(url: String) -> Result<(), String> {
    if url.starts_with("https://") || url.starts_with("com.epicgames.launcher://apps/") { abrir_uri(&url) } else { Err("endereço inválido".into()) }
}

fn api(url: String) -> Option<Value> { ureq::get(&url).timeout(Duration::from_secs(10)).call().ok()?.into_json().ok() }

fn credenciais(chave: &str) -> Result<String, String> {
    if chave.len() != 32 || !chave.chars().all(|c| c.is_ascii_hexdigit()) { return Err("Chave da Steam inválida".into()); }
    let dir = steamlocate::SteamDir::locate().map_err(|_| "Steam não encontrada")?;
    let conta = fs::read_dir(dir.path().join("userdata")).map_err(|_| "Conta não encontrada")?.flatten()
        .filter_map(|u| {
            let id: u64 = u.file_name().to_str()?.parse().ok()?;
            let m = fs::metadata(u.path().join("config/localconfig.vdf")).ok()?.modified().ok()?;
            (id > 0).then_some((m, id))
        }).max().ok_or("Conta não encontrada")?.1;
    Ok(format!("key={chave}&steamid={}", 76561197960265728u64 + conta))
}

#[tauri::command(async)]
fn possuidos(chave: String) -> Result<Vec<Jogo>, String> {
    let c = credenciais(&chave)?;
    let j = api(format!("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?{c}&include_appinfo=1&include_played_free_games=1"))
        .ok_or("A Steam recusou o pedido: confira a chave e a internet")?;
    Ok(j["response"]["games"].as_array().into_iter().flatten().filter_map(|g| {
        let id = g["appid"].as_u64()? as u32;
        Some(Jogo { chave: format!("steam:{id}"), nome: g["name"].as_str()?.into(), launcher: "Steam", appid: Some(id), minutos: g["playtime_forever"].as_u64().map(|m| m as u32), instalado: false, bytes: None, disco: String::new(), ultimo: g["rtime_last_played"].as_u64().unwrap_or(0) as u32, pasta: String::new(), alvo: String::new(), ..Default::default() })
    }).collect())
}

#[tauri::command(async)]
fn conquistas(chave: String, id: u32) -> Vec<(bool, String, String)> {
    let Ok(c) = credenciais(&chave) else { return vec![] };
    let Some(p) = api(format!("https://api.steampowered.com/ISteamUserStats/GetPlayerAchievements/v1/?{c}&appid={id}")) else { return vec![] };
    let s = api(format!("https://api.steampowered.com/ISteamUserStats/GetSchemaForGame/v2/?key={chave}&appid={id}&l=brazilian")).unwrap_or_default();
    let schema = s["game"]["availableGameStats"]["achievements"].as_array();
    p["playerstats"]["achievements"].as_array().into_iter().flatten().map(|a| {
        let feita = a["achieved"].as_u64() == Some(1);
        let info = schema.and_then(|l| l.iter().find(|x| x["name"] == a["apiname"]));
        let t = |k: &str| info.and_then(|x| x[k].as_str()).unwrap_or("").to_string();
        (feita, t("displayName"), t(if feita { "icon" } else { "icongray" }))
    }).collect()
}

#[tauri::command]
fn instalar(id: u32) -> Result<(), String> { abrir_uri(&format!("steam://install/{id}")) }

#[tauri::command]
fn executar(caminho: String) -> Result<(), String> {
    let exe = PathBuf::from(&caminho);
    if !caminho.to_lowercase().ends_with(".exe") || !exe.is_file() { return Err("Arquivo .exe não encontrado".into()); }
    Command::new(&exe).current_dir(exe.parent().ok_or("pasta inválida")?).spawn().map(|_| ()).map_err(|e| e.to_string())
}

// Mantém só textos em português ou inglês
fn pt_ou_en(t: &str) -> bool {
    let comuns = ["the", "and", "to", "of", "for", "you", "with", "is", "now", "não", "com", "uma", "você", "em", "dos", "mais"];
    !t.chars().any(|c| matches!(c, '\u{0400}'..='\u{06FF}' | '\u{0E00}'..='\u{0E7F}' | '\u{3040}'..='\u{D7AF}'))
        && t.to_lowercase().split(|c: char| !c.is_alphabetic()).filter(|p| comuns.contains(p)).count() >= 2
}

#[derive(Serialize)]
struct Noticia { appid: u32, titulo: String, url: String, resumo: String, data: u64 }

#[tauri::command(async)]
fn noticias(ids: Vec<u32>) -> Vec<Noticia> {
    let mut v = vec![];
    for id in ids.into_iter().take(20) {
        let url = format!("https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid={id}&count=10&maxlength=400&feeds=steam_community_announcements");
        let Ok(r) = ureq::get(&url).timeout(Duration::from_secs(8)).call() else { continue };
        let Ok(j) = r.into_json::<Value>() else { continue };
        for n in j["appnews"]["newsitems"].as_array().into_iter().flatten().filter(|n| pt_ou_en(&format!("{} {}", n["title"].as_str().unwrap_or(""), n["contents"].as_str().unwrap_or("")))).take(3) {
            let s = |c: &str| n[c].as_str().unwrap_or("").to_string();
            v.push(Noticia { appid: id, titulo: s("title"), url: s("url"), resumo: s("contents"), data: n["date"].as_u64().unwrap_or(0) });
        }
    }
    v.sort_by(|a, b| b.data.cmp(&a.data));
    v
}

// Capas direto do cache da Steam, inclusive nas subpastas usadas por jogos novos
fn achar(dir: &Path, nomes: &[&str]) -> Option<PathBuf> {
    nomes.iter().map(|n| dir.join(n)).find(|p| p.is_file()).or_else(|| {
        fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| achar(&e.path(), nomes))
    })
}

fn imagem(caminho: &str) -> Option<Vec<u8>> {
    if let Some(nome) = caminho.strip_prefix("/custom/") {
        return artes::ler_custom(nome);
    }
    let (id, tipo) = caminho.trim_start_matches('/').split_once('/')?;
    let id: u32 = id.parse().ok()?;
    let nomes: &[&str] = match tipo {
        "capa" => &["library_600x900.jpg", "library_capsule.jpg"],
        "hero" => &["library_hero.jpg"],
        "logo" => &["logo.png"],
        _ => return None,
    };
    let cache = steamlocate::SteamDir::locate().ok()?.path().join("appcache/librarycache");
    let arq = achar(&cache.join(id.to_string()), nomes)
        .or_else(|| nomes.iter().map(|n| cache.join(format!("{id}_{n}"))).find(|p| p.is_file()))?;
    fs::read(arq).ok()
}

fn main() {
    tauri::Builder::default()
        .register_uri_scheme_protocol("capa", |_ctx, req| {
            let r = tauri::http::Response::builder();
            match imagem(req.uri().path()) { Some(b) => r.body(b), None => r.status(404).body(Vec::new()) }.unwrap()
        })
        .invoke_handler(tauri::generate_handler![listar_jogos, jogar, abrir, noticias, possuidos, conquistas, instalar, executar, discos, extras::sessoes, extras::detalhe, extras::promocoes, extras::abrir_pasta, extras::tela_cheia, extras::iniciar_com_windows, contas::entrar, contas::epic_codigo, contas::contas, contas::sair, contas::conta_epic, contas::conta_gog, artes::sgdb_status, artes::sgdb_salvar, artes::sgdb_buscar_jogos, artes::sgdb_buscar_artes, artes::artes_personalizadas, artes::arte_definir, artes::arte_limpar, extras::medir_jogo])
        .setup(|app| {
            let a = MenuItem::with_id(app, "abrir", "Abrir", true, None::<&str>)?;
            let s = MenuItem::with_id(app, "sair", "Sair", true, None::<&str>)?;
            TrayIconBuilder::new().icon(app.default_window_icon().unwrap().clone()).menu(&Menu::with_items(app, &[&a, &s])?)
                .on_menu_event(|app, e| if e.id.as_ref() == "sair" { app.exit(0) } else if let Some(w) = app.get_webview_window("main") { let _ = w.show(); let _ = w.set_focus(); }).build(app)?;
            if std::env::args().any(|x| x == "--bandeja") { if let Some(w) = app.get_webview_window("main") { let _ = w.hide(); } }
            extras::vigiar();
            Ok(())
        })
        .on_window_event(|w, e| match e {
            tauri::WindowEvent::CloseRequested { api, .. } if w.label() == "main" => { api.prevent_close(); let _ = w.hide(); }
            // Arrastar .exe para a janela adiciona o jogo
            tauri::WindowEvent::DragDrop(d) => {
                let js = match d {
                    tauri::DragDropEvent::Enter { .. } => "window.arrastando&&arrastando(true)".to_string(),
                    tauri::DragDropEvent::Leave => "window.arrastando&&arrastando(false)".to_string(),
                    tauri::DragDropEvent::Drop { paths, .. } => format!("window.soltarArquivos&&soltarArquivos({})", serde_json::to_string(paths).unwrap_or_else(|_| "[]".into())),
                    _ => return,
                };
                if let Some(wv) = w.app_handle().get_webview_window("main") { let _ = wv.eval(&js); }
            }
            _ => {}
        })
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o app");
}
