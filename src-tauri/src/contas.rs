// Login nas contas da Epic e da GOG (OAuth) e lista de todos os jogos comprados
use crate::{api, Jogo};
use serde_json::{json, Map, Value};
use std::{collections::{HashMap, HashSet}, fs, path::PathBuf, sync::{mpsc, Mutex}, time::Duration};
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder};

// Mesmos clientes públicos usados pelo Legendary/Heroic (Epic) e pelo GOG Galaxy
const EPIC_BASIC: &str = "Basic MzRhMDJjZjhmNDQxNGUyOWIxNTkyMTg3NmRhMzZmOWE6ZGFhZmJjY2M3Mzc3NDUwMzlkZmZlNTNkOTRmYzc2Y2Y=";
const EPIC_OAUTH: &str = "https://account-public-service-prod03.ol.epicgames.com/account/api/oauth/token";
const EPIC_LIB: &str = "https://library-service.live.use1a.on.epicgames.com/library/api/public";
pub const EPIC_LOGIN: &str = "https://www.epicgames.com/id/login?redirectUrl=https%3A%2F%2Fwww.epicgames.com%2Fid%2Fapi%2Fredirect%3FclientId%3D34a02cf8f4414e29b15921876da36f9a%26responseType%3Dcode";
const GOG_ID: &str = "46899977096215655";
const GOG_SECRET: &str = "9d85c43b1482497dbbce61f6e4aa173a433796eeae2ca8c5f6129f2dc4de46d9";
const GOG_REDIRECT: &str = "https://embed.gog.com/on_login_success?origin=client";
const RETORNO: &str = "https://biblioteca.localhost/retorno";

// Na página final do login da Epic o código vem no corpo (JSON); o script o devolve pela URL
const SCRIPT_EPIC: &str = r#"(function(){if(!location.href.includes("/id/api/redirect"))return;const t=setInterval(()=>{try{const j=JSON.parse(document.body.innerText);clearInterval(t);if(j.authorizationCode)location.href="https://biblioteca.localhost/retorno?code="+encodeURIComponent(j.authorizationCode)}catch(e){}},300)})();"#;

// ---------- Cofre de Credenciais do Windows ----------
fn cofre(loja: &str) -> Result<keyring::Entry, String> { keyring::Entry::new("biblioteca-jogos", loja).map_err(|e| e.to_string()) }
fn guardar(loja: &str, v: &Value) -> Result<(), String> { cofre(loja)?.set_password(&v.to_string()).map_err(|e| format!("Não consegui salvar o login: {e}")) }
fn lido(loja: &str) -> Option<Value> { serde_json::from_str(&cofre(loja).ok()?.get_password().ok()?).ok() }

// ---------- HTTP ----------
fn erro(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(c, r) => format!("HTTP {c}: {}", r.into_string().unwrap_or_default().chars().take(160).collect::<String>()),
        e => e.to_string(),
    }
}
fn get(url: &str, token: &str, q: &[(&str, &str)]) -> Result<Value, String> {
    let mut r = ureq::get(url).set("Authorization", &format!("Bearer {token}")).timeout(Duration::from_secs(20));
    for (k, v) in q { if !v.is_empty() { r = r.query(k, v); } }
    r.call().map_err(erro)?.into_json().map_err(|e| e.to_string())
}

// Roda f em até 8 threads ao mesmo tempo
fn paralelo<T: Sync, R: Send>(itens: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let f = &f;
    let tam = itens.len().div_ceil(8).max(1);
    std::thread::scope(|s| {
        let h: Vec<_> = itens.chunks(tam).map(|c| s.spawn(move || c.iter().map(f).collect::<Vec<R>>())).collect();
        h.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

// ---------- Cache de capas e detalhes (evita baixar tudo a cada abertura) ----------
static TRAVA: Mutex<()> = Mutex::new(());
fn meta_arq() -> PathBuf { PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join("biblioteca-jogos-meta.json") }
fn meta() -> Map<String, Value> { fs::read_to_string(meta_arq()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
fn gravar_meta(novos: Vec<(String, Value)>) -> Map<String, Value> {
    let _t = TRAVA.lock();
    let mut m = meta();
    if !novos.is_empty() { m.extend(novos); let _ = fs::write(meta_arq(), Value::Object(m.clone()).to_string()); }
    m
}
fn texto(m: &Value, k: &str) -> Option<String> { m[k].as_str().filter(|s| !s.is_empty()).map(String::from) }
fn lista(m: &Value, k: &str) -> Option<Vec<String>> {
    let v: Vec<String> = m[k].as_array()?.iter().filter_map(|x| x.as_str().map(String::from)).collect();
    (!v.is_empty()).then_some(v)
}

// ---------- Janela de login ----------
async fn janela(app: AppHandle, rotulo: &str, titulo: &str, url: &str, script: &str, pegar: fn(&Url) -> Option<String>) -> Result<String, String> {
    if let Some(w) = app.get_webview_window(rotulo) { let _ = w.set_focus(); return Err("A janela de login já está aberta".into()); }
    let (tx, rx) = mpsc::channel::<Option<String>>();
    let fim = tx.clone();
    let w = WebviewWindowBuilder::new(&app, rotulo, WebviewUrl::External(url.parse().map_err(|_| "endereço de login inválido")?))
        .title(titulo).inner_size(520.0, 780.0).center()
        .initialization_script(script)
        .on_navigation(move |u| match pegar(u) { Some(c) => { let _ = tx.send(Some(c)); false } None => true })
        .build().map_err(|e| e.to_string())?;
    w.on_window_event(move |e| if let tauri::WindowEvent::Destroyed = e { let _ = fim.send(None); });
    let r = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten()).await.map_err(|e| e.to_string())?;
    let _ = w.close();
    r.ok_or_else(|| "Login cancelado".into())
}
fn codigo_da_url(u: &Url, inicio: &str) -> Option<String> {
    u.as_str().starts_with(inicio).then(|| u.query_pairs().find(|(k, _)| k == "code").map(|(_, v)| v.into_owned())).flatten()
}

#[tauri::command]
pub async fn entrar(app: AppHandle, loja: String) -> Result<(), String> {
    match loja.as_str() {
        "epic" => {
            let c = janela(app, "login_epic", "Entrar na Epic Games", EPIC_LOGIN, SCRIPT_EPIC, |u| codigo_da_url(u, RETORNO)).await?;
            tauri::async_runtime::spawn_blocking(move || epic_codigo(c)).await.map_err(|e| e.to_string())?
        }
        "gog" => {
            let url = format!("https://auth.gog.com/auth?client_id={GOG_ID}&redirect_uri=https%3A%2F%2Fembed.gog.com%2Fon_login_success%3Forigin%3Dclient&response_type=code&layout=client2");
            let c = janela(app, "login_gog", "Entrar na GOG", &url, "", |u| codigo_da_url(u, "https://embed.gog.com/on_login_success")).await?;
            tauri::async_runtime::spawn_blocking(move || gog_token(&[("grant_type", "authorization_code"), ("code", &c), ("redirect_uri", GOG_REDIRECT)]).map(|_| ()))
                .await.map_err(|e| e.to_string())?
        }
        _ => Err("Loja desconhecida".into()),
    }
}

// Aceita o código puro ou o JSON inteiro copiado da página da Epic
#[tauri::command(async)]
pub fn epic_codigo(codigo: String) -> Result<(), String> {
    let t = codigo.trim();
    let c = serde_json::from_str::<Value>(t).ok().and_then(|j| j["authorizationCode"].as_str().map(String::from)).unwrap_or_else(|| t.trim_matches('"').to_string());
    if c.len() < 10 || c.contains(char::is_whitespace) { return Err("Código da Epic inválido".into()); }
    epic_token(&[("grant_type", "authorization_code"), ("code", &c)]).map(|_| ())
}

#[tauri::command]
pub fn contas() -> Value {
    json!({ "epic": lido("epic").map(|v| v["nome"].as_str().unwrap_or("conectada").to_string()), "gog": lido("gog").map(|_| "conectada") })
}

#[tauri::command]
pub fn sair(loja: String) -> Result<(), String> {
    if !matches!(loja.as_str(), "epic" | "gog") { return Err("Loja desconhecida".into()); }
    match cofre(&loja)?.delete_credential() { Ok(()) | Err(keyring::Error::NoEntry) => Ok(()), Err(e) => Err(e.to_string()) }
}

// ---------- Epic ----------
fn epic_token(pares: &[(&str, &str)]) -> Result<Value, String> {
    let mut f = vec![("token_type", "eg1")];
    f.extend_from_slice(pares);
    let j: Value = ureq::post(EPIC_OAUTH).set("Authorization", EPIC_BASIC).timeout(Duration::from_secs(20)).send_form(&f).map_err(erro)?.into_json().map_err(|e| e.to_string())?;
    let (Some(r), Some(_)) = (j["refresh_token"].as_str(), j["account_id"].as_str()) else { return Err("A Epic não devolveu o login".into()) };
    guardar("epic", &json!({ "refresh": r, "conta": j["account_id"], "nome": j["displayName"] }))?;
    Ok(j)
}

fn resumo_epic(it: &Value) -> Value {
    let imgs = it["keyImages"].as_array().cloned().unwrap_or_default();
    let img = |tipos: &[&str], tam: &str| tipos.iter().find_map(|t| imgs.iter().find(|k| k["type"] == *t)?["url"].as_str().map(String::from))
        .map(|u| if tam.is_empty() { u } else { format!("{u}{}{tam}", if u.contains('?') { '&' } else { '?' }) });
    let cats: Vec<&str> = it["categories"].as_array().into_iter().flatten().filter_map(|c| c["path"].as_str()).collect();
    let jogo = it["mainGameItem"].is_null() && !cats.iter().any(|c| matches!(*c, "addons" | "digitalextras" | "plugins" | "engines" | "addons/launchable"));
    let dev = it["developerDisplayName"].as_str().or(it["developer"].as_str()).filter(|d| !d.is_empty());
    let data = it["releaseInfo"].as_array().into_iter().flatten().filter_map(|r| r["dateAdded"].as_str()).min().map(|d| d.chars().take(10).collect::<String>());
    json!({
        "jogo": jogo, "nome": it["title"],
        "capa": img(&["DieselGameBoxTall", "OfferImageTall", "Thumbnail"], "h=480&w=360&resize=1"),
        "hero": img(&["DieselGameBox", "OfferImageWide", "DieselStoreFrontWide"], "w=1280&resize=1"),
        "logo": img(&["DieselGameBoxLogo"], ""),
        "dev": dev.map(|d| vec![d]), "data": data,
    })
}

#[tauri::command(async)]
pub fn conta_epic() -> Result<Vec<Jogo>, String> {
    let s = lido("epic").ok_or("Epic não conectada")?;
    let j = epic_token(&[("grant_type", "refresh_token"), ("refresh_token", s["refresh"].as_str().unwrap_or(""))])
        .map_err(|e| format!("O login da Epic expirou, entre de novo em ⚙ > Conta ({e})"))?;
    let tk = j["access_token"].as_str().unwrap_or("").to_string();
    let conta = j["account_id"].as_str().unwrap_or("").to_string();

    // Biblioteca completa (paginada)
    let (mut recs, mut cursor) = (vec![], String::new());
    for _ in 0..100 {
        let p = get(&format!("{EPIC_LIB}/items"), &tk, &[("includeMetadata", "true"), ("cursor", &cursor)])?;
        recs.extend(p["records"].as_array().cloned().unwrap_or_default());
        match p["responseMetadata"]["nextCursor"].as_str() { Some(c) if !c.is_empty() && c != cursor => cursor = c.into(), _ => break }
    }
    recs.retain(|r| r["namespace"].as_str().is_some_and(|n| n != "ue") && r["catalogItemId"].is_string());

    // Horas registradas pela própria Epic
    let horas: HashMap<String, u64> = get(&format!("{EPIC_LIB}/playtime/account/{conta}/all"), &tk, &[]).ok()
        .and_then(|v| v.as_array().cloned()).unwrap_or_default().iter()
        .filter_map(|p| Some((p["artifactId"].as_str()?.to_string(), p["totalTime"].as_u64()?))).collect();

    // Nome, capas e detalhes pelo catálogo (só o que ainda não está no cache)
    let cache = meta();
    let mut por_ns: HashMap<String, Vec<String>> = HashMap::new();
    for r in &recs {
        let id = r["catalogItemId"].as_str().unwrap_or("");
        if !cache.contains_key(&format!("epic:{id}")) { por_ns.entry(r["namespace"].as_str().unwrap_or("").into()).or_default().push(id.into()); }
    }
    let grupos: Vec<(String, Vec<String>)> = por_ns.into_iter().flat_map(|(ns, ids)| ids.chunks(50).map(|c| (ns.clone(), c.to_vec())).collect::<Vec<_>>()).collect();
    let novos = paralelo(&grupos, |(ns, ids)| {
        get(&format!("https://catalog-public-service-prod06.ol.epicgames.com/catalog/api/shared/namespace/{ns}/bulk/items"), &tk,
            &[("id", &ids.join(",")), ("includeDLCDetails", "true"), ("includeMainGameDetails", "true"), ("country", "BR"), ("locale", "pt-BR")]).ok()
    });
    let novos: Vec<(String, Value)> = novos.into_iter().flatten().filter_map(|m| m.as_object().cloned()).flatten().map(|(id, it)| (format!("epic:{id}"), resumo_epic(&it))).collect();
    let cache = gravar_meta(novos);

    let mut vistos = HashSet::new();
    Ok(recs.iter().filter_map(|r| {
        let (ns, id) = (r["namespace"].as_str()?, r["catalogItemId"].as_str()?);
        let app = r["appName"].as_str().filter(|a| !a.is_empty()).unwrap_or(id);
        let m = cache.get(&format!("epic:{id}"))?;
        if m["jogo"] != true { return None; }
        let nome = texto(m, "nome")?;
        if !vistos.insert(nome.to_lowercase()) { return None; }
        Some(Jogo {
            chave: format!("epic:{app}"), nome, launcher: "Epic", instalado: false,
            minutos: horas.get(app).map(|s| (s / 60) as u32),
            capa: texto(m, "capa"), hero: texto(m, "hero"), logo: texto(m, "logo"), dev: lista(m, "dev"), lancamento: texto(m, "data"),
            instalar: Some(format!("com.epicgames.launcher://apps/{ns}%3A{id}%3A{app}?action=install")), catalogo: Some(id.into()),
            ..Default::default()
        })
    }).collect())
}

// ---------- GOG ----------
fn gog_token(pares: &[(&str, &str)]) -> Result<Value, String> {
    let mut r = ureq::get("https://auth.gog.com/token").query("client_id", GOG_ID).query("client_secret", GOG_SECRET).timeout(Duration::from_secs(20));
    for (k, v) in pares { r = r.query(k, v); }
    let j: Value = r.call().map_err(erro)?.into_json().map_err(|e| e.to_string())?;
    let rt = j["refresh_token"].as_str().ok_or("A GOG não devolveu o login")?;
    guardar("gog", &json!({ "refresh": rt, "conta": j["user_id"] }))?;
    Ok(j)
}

fn resumo_gog(v: &Value) -> Value {
    let link = |k: &str| v["_links"][k]["href"].as_str().map(|h| h.replace("{formatter}", ""));
    let dev: Vec<&str> = v["_embedded"]["developers"].as_array().into_iter().flatten().filter_map(|d| d["name"].as_str()).collect();
    let data = v["_embedded"]["product"]["globalReleaseDate"].as_str().map(|d| d.chars().take(10).collect::<String>());
    json!({ "capa": link("boxArtImage"), "hero": link("backgroundImage"), "logo": link("logo"), "dev": dev, "data": data })
}

#[tauri::command(async)]
pub fn conta_gog() -> Result<Vec<Jogo>, String> {
    let s = lido("gog").ok_or("GOG não conectada")?;
    let j = gog_token(&[("grant_type", "refresh_token"), ("refresh_token", s["refresh"].as_str().unwrap_or(""))])
        .map_err(|e| format!("O login da GOG expirou, entre de novo em ⚙ > Conta ({e})"))?;
    let tk = j["access_token"].as_str().unwrap_or("").to_string();

    let mut prods = vec![];
    for pg in 1..=100u64 {
        let p = get("https://embed.gog.com/account/getFilteredProducts", &tk, &[("mediaType", "1"), ("sortBy", "title"), ("page", &pg.to_string())])?;
        prods.extend(p["products"].as_array().cloned().unwrap_or_default());
        if pg >= p["totalPages"].as_u64().unwrap_or(1) { break; }
    }
    prods.retain(|p| p["id"].is_u64() && p["isGame"] != false);

    let cache = meta();
    let faltam: Vec<u64> = prods.iter().filter_map(|p| p["id"].as_u64()).filter(|id| !cache.contains_key(&format!("gog:{id}"))).collect();
    let novos: Vec<(String, Value)> = paralelo(&faltam, |id| api(format!("https://api.gog.com/v2/games/{id}?locale=pt-BR")).map(|v| (format!("gog:{id}"), resumo_gog(&v))))
        .into_iter().flatten().collect();
    let cache = gravar_meta(novos);

    Ok(prods.iter().filter_map(|p| {
        let id = p["id"].as_u64()?;
        let m = cache.get(&format!("gog:{id}")).cloned().unwrap_or_default();
        let img = p["image"].as_str().map(|i| format!("https:{i}"));
        Some(Jogo {
            chave: format!("gog:{id}"), nome: p["title"].as_str()?.trim().into(), launcher: "GOG", instalado: false,
            capa: texto(&m, "capa").or_else(|| img.as_ref().map(|i| format!("{i}_196.jpg"))),
            hero: texto(&m, "hero").or_else(|| img.as_ref().map(|i| format!("{i}.jpg"))),
            logo: texto(&m, "logo"), dev: lista(&m, "dev"), lancamento: texto(&m, "data"),
            instalar: Some("https://www.gog.com/account".into()),
            ..Default::default()
        })
    }).collect())
}
