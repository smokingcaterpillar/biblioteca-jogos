const obter=(k,d)=>JSON.parse(localStorage[k]||d), gravar=(k,v)=>localStorage[k]=JSON.stringify(v);
let colecao="";
const colecoes=()=>obter("colecoes",'{"Favoritos":[]}');
function extraFiltro(j){return !colecao||(colecoes()[colecao]||[]).includes(j.chave)}
async function juntar(){
 const s=await invoke("sessoes"),m=new Map();
 todos.forEach(j=>{if(j.appid==null){j.minutos=Math.max(j.minutos||0,s[j.chave]?.m||0);j.ultimo=j.ultimo||s[j.chave]?.u||0}});
 todos.sort((a,b)=>b.instalado-a.instalado).forEach(j=>{const k=j.nome.toLowerCase().replace(/[^\p{L}\p{N}]/gu,""),o=m.get(k);if(!o)m.set(k,j);else if(o.launcher!==j.launcher)(o.tambem??=[]).push(j.launcher);else m.set(j.chave,j)});
 todos=[...m.values()];
}
const nav=el("nav");nav.id="col";$("jogos").before(nav);
function barra(){
 const c=colecoes(),bot=(t,f,on)=>{const b=el("button",t,on?"on":"");b.onclick=f;return b};
 const campo=el("input");campo.placeholder="+ Nova coleção";campo.onkeydown=e=>{const n=campo.value.trim();if(e.key==="Enter"&&n){c[n]??=[];gravar("colecoes",c);barra();painel(lista[sel])}};
 nav.replaceChildren(el("b","COLEÇÕES"),bot("Todos os jogos",()=>{colecao="";barra();desenhar()},!colecao),...Object.keys(c).map(n=>bot(`${n} (${c[n].length})`,()=>{colecao=n;barra();desenhar()},colecao===n)),campo);
}
const mais=el("div");$("tiles").before(mais);
async function painel(j){
 mais.replaceChildren();$("pasta").hidden=!j?.instalado;if(!j)return;
 $("pasta").onclick=()=>invoke("abrir_pasta",{pasta:j.pasta||j.caminho.replace(/[\\/][^\\/]*$/,"")});
 const st=el("select"),c=colecoes();["Sem status","Jogando","Zerado","Na fila","Abandonei"].forEach(o=>st.add(new Option(o)));
 st.value=obter("status","{}")[j.chave]||"Sem status";st.onchange=()=>gravar("status",{...obter("status","{}"),[j.chave]:st.value});
 const cs=el("div","","chips");Object.keys(c).forEach(n=>{const b=el("button",n,c[n].includes(j.chave)?"on":"");b.onclick=()=>{c[n]=c[n].includes(j.chave)?c[n].filter(x=>x!==j.chave):[...c[n],j.chave];gravar("colecoes",c);barra();painel(j)};cs.append(b)});
 const ficha=el("div","","ficha");mais.append(st,cs,ficha);
 if(j.launcher==="Manual"){
  const box=el("div","","acoes"),ren=el("button","Renomear"),rem=el("button","Remover da biblioteca");box.append(ren,rem);mais.append(box);
  const salvarM=f=>{localStorage.manuais=JSON.stringify(f(manuais()));carregar()};
  ren.onclick=()=>{const i=el("input");i.value=j.nome;box.replaceChildren(i);i.focus();i.onkeydown=e=>{if(e.key==="Enter"&&i.value.trim())salvarM(l=>l.map(m=>m.chave===j.chave?{...m,nome:i.value.trim()}:m));else if(e.key==="Escape")painel(j)}};
  rem.onclick=()=>{if(!rem.dataset.ok){rem.dataset.ok=1;rem.textContent="Clique de novo para confirmar";return}
   const c2=colecoes();for(const n in c2)c2[n]=c2[n].filter(x=>x!==j.chave);gravar("colecoes",c2);
   const s=obter("status","{}");delete s[j.chave];gravar("status",s);toast(j.nome+" removido da biblioteca");salvarM(l=>l.filter(m=>m.chave!==j.chave))};
 }
 const campo=(rotulo,valores)=>{const c=el("div"),t=el("div","","tags");valores.forEach(v=>t.append(el("span",v)));c.append(el("small",rotulo),t);ficha.append(c)};
 if(j.tambem)campo("TAMBÉM NA",j.tambem);
 if(j.appid){const d=await invoke("detalhe",{id:j.appid});if(d&&lista[sel]===j){campo("LANÇAMENTO",[d.release_date?.date||"—"]);campo("DESENVOLVEDORA",d.developers||["—"])}}
 else{if(j.lancamento)campo("LANÇAMENTO",[new Date(j.lancamento+"T12:00").toLocaleDateString("pt-BR")]);if(j.dev)campo("DESENVOLVEDORA",j.dev)}
}
const escBase=escolher;escolher=i=>{escBase(i);painel(lista[sel])};
const tP=el("button","Promoções","aba");tP.id="tP";$("tR").after(tP);
const tela=el("button","⛶");tela.title="Tela cheia";$("cfg").after(tela);
const cheia=()=>{document.body.classList.toggle("tv");invoke("tela_cheia")};tela.onclick=cheia;
const pg=el("main");pg.id="promo";pg.hidden=true;pg.innerHTML='<div id="pgrade"></div><aside><div id="parte" style="aspect-ratio:16/9;background:center/cover"></div><div class="info"><h2 id="pnome">Carregando…</h2><p id="ppreco"></p><button id="ploja" hidden>Ver na Steam</button></div></aside>';$("news").after(pg);
let ofertas;
async function promos(){
 ofertas??=await invoke("promocoes");
 const ver=o=>{$("pnome").textContent=o.nome;$("ppreco").textContent=`-${o.desconto}% · R$ ${(o.preco/100).toFixed(2).replace(".",",")}${o.desejado?" · na sua lista de desejos":""}`;$("parte").style.backgroundImage=hero(o.id);$("ploja").hidden=false;$("ploja").onclick=()=>invoke("abrir",{url:`https://store.steampowered.com/app/${o.id}`})};
 $("pgrade").replaceChildren(...ofertas.map(o=>{const c=el("button","","capa"),q=el("span",o.nome,"quadro"),img=new Image();c.style.setProperty("--m",o.desejado?"#e8b923":cores.Steam);img.loading="lazy";foto(img,o.id,"capa","library_600x900.jpg");q.append(img);c.append(el("span",(o.desejado?"★ ":"")+"-"+o.desconto+"%","faixa"),q);c.onclick=()=>ver(o);c.onmousemove=paralaxe;return c}));
 if(ofertas[0])ver(ofertas[0]);else{$("pnome").textContent="Sem promoções (verifique a internet)";ofertas=undefined}
}
tP.onclick=()=>aba(3);
const abaBase=aba;aba=t=>{nav.hidden=t===1||t===3;pg.hidden=t!==3;tP.classList.toggle("on",t===3);if(t!==3)return abaBase(t);tab=3;["jogos","news","total"].forEach(i=>$(i).hidden=true);["tJ","tN","tR"].forEach(i=>$(i).classList.remove("on"));promos()};
const auto=el("button");const rot=()=>auto.textContent="Iniciar com o Windows: "+(localStorage.auto?"ligado":"desligado");rot();
auto.onclick=()=>{const l=!localStorage.auto;invoke("iniciar_com_windows",{ligar:l}).then(()=>{l?localStorage.auto="1":delete localStorage.auto;rot()})};$("s1").append(auto);

// ---------- SteamGridDB / Trocar arte ----------
async function statusSgdb(){
 const ok=await invoke("sgdb_status").catch(()=>false);
 $("st-sgdb").textContent=ok?"Configurada":"Não configurada";
 $("out-sgdb").hidden=!ok;
}
$("save-sgdb").onclick=()=>{
 const v=$("sgdb-chave").value.trim();
 if(!v){$("aviso").textContent="Cole a chave da SteamGridDB";return}
 invoke("sgdb_salvar",{chave:v}).then(()=>{$("sgdb-chave").value="";$("aviso").textContent="Chave da SteamGridDB salva!";statusSgdb()}).catch(e=>$("aviso").textContent=e);
};
$("out-sgdb").onclick=()=>invoke("sgdb_salvar",{chave:""}).then(()=>{$("aviso").textContent="Chave da SteamGridDB removida";statusSgdb()}).catch(e=>$("aviso").textContent=e);
statusSgdb();

const modal=el("div");modal.id="modal-arte";modal.hidden=true;
modal.innerHTML='<div class="modal-box"><div class="modal-topo"><h3 id="arte-titulo">Trocar arte</h3><button id="arte-fechar">Fechar</button></div><div class="modal-linha"><button class="aba on" data-t="capa">Capa</button><button class="aba" data-t="hero">Hero</button><button class="aba" data-t="logo">Logo</button><button id="arte-reset" style="margin-left:auto">Restaurar padrão</button></div><div class="modal-linha"><input id="arte-busca" placeholder="Nome do jogo na SteamGridDB"><button id="arte-buscar">Buscar</button></div><div id="arte-jogos"></div><div id="arte-msg"></div><div id="arte-grade"></div><div class="modal-linha"><input id="arte-url" placeholder="Ou cole uma URL https:// ou caminho local (.png/.jpg/.webp)"><button id="arte-aplicar">Aplicar</button></div></div>';
document.body.append(modal);

let arteJogo=null,arteTipo="capa",arteSgdbId=null;
async function aplicarArte(url){
 if(!arteJogo)return;
 try{
  const finalUrl=await invoke("arte_definir",{chave:arteJogo.chave,tipo:arteTipo,url});
  const prop=arteTipo==="capa"?"customCapa":arteTipo==="hero"?"customHero":"customLogo";
  todos.filter(x=>x.chave===arteJogo.chave).forEach(x=>x[prop]=finalUrl||undefined);
  arteJogo[prop]=finalUrl||undefined;
  $("arte-msg").textContent="Arte atualizada!";
  const k=arteJogo.chave;desenhar();const i=lista.findIndex(x=>x.chave===k);if(i>=0)escolher(i);
 }catch(e){$("arte-msg").textContent=String(e)}
}
async function carregarOpcoesArte(id){
 arteSgdbId=id;
 $("arte-msg").textContent="Carregando opções…";
 $("arte-grade").classList.toggle("wide",arteTipo!=="capa");
 $("arte-grade").replaceChildren();
 try{
  const res=await invoke("sgdb_buscar_artes",{sgdbId:id,tipo:arteTipo});
  if(!res.length){$("arte-msg").textContent="Nenhuma imagem encontrada para esse tipo.";return}
  $("arte-msg").textContent=`${res.length} opções — clique para aplicar:`;
  $("arte-grade").replaceChildren(...res.map(item=>{
   const b=el("button","","arte-op"+(arteTipo==="logo"?" logo":""));
   const img=new Image();img.loading="lazy";img.src=item.thumb||item.url;b.append(img);
   b.onclick=()=>aplicarArte(item.url);
   return b;
  }));
 }catch(e){$("arte-msg").textContent=String(e)}
}
async function buscarSgdb(){
 const q=$("arte-busca").value.trim();
 if(!q)return;
 $("arte-msg").textContent="Buscando na SteamGridDB…";
 $("arte-jogos").replaceChildren();$("arte-grade").replaceChildren();
 try{
  const jogos=await invoke("sgdb_buscar_jogos",{nome:q});
  if(!jogos.length){$("arte-msg").textContent="Nenhum jogo encontrado na SteamGridDB.";return}
  $("arte-jogos").replaceChildren(...jogos.map((g,idx)=>{
   const b=el("button",g.name,idx===0?"on":"");
   b.onclick=()=>{[...$("arte-jogos").children].forEach(x=>x.classList.remove("on"));b.classList.add("on");carregarOpcoesArte(g.id)};
   return b;
  }));
  carregarOpcoesArte(jogos[0].id);
 }catch(e){$("arte-msg").textContent=String(e)}
}
function abrirTrocarArte(j){
 if(!j)return;
 arteJogo=j;arteTipo="capa";arteSgdbId=null;
 $("arte-titulo").textContent="Trocar arte — "+j.nome;
 $("arte-busca").value=j.nome;$("arte-url").value="";
 $("arte-jogos").replaceChildren();$("arte-grade").replaceChildren();$("arte-msg").textContent="";
 modal.querySelectorAll("[data-t]").forEach(b=>b.classList.toggle("on",b.dataset.t==="capa"));
 modal.hidden=false;
 invoke("sgdb_status").then(ok=>{if(ok)buscarSgdb();else $("arte-msg").textContent="Configure sua chave da SteamGridDB em ⚙ > Conta, ou cole uma URL/arquivo local abaixo."});
}
modal.querySelectorAll("[data-t]").forEach(b=>b.onclick=()=>{
 arteTipo=b.dataset.t;
 modal.querySelectorAll("[data-t]").forEach(x=>x.classList.toggle("on",x===b));
 if(arteSgdbId)carregarOpcoesArte(arteSgdbId);
});
$("arte-buscar").onclick=buscarSgdb;
$("arte-busca").onkeydown=e=>{if(e.key==="Enter")buscarSgdb()};
$("arte-aplicar").onclick=()=>aplicarArte($("arte-url").value);
$("arte-reset").onclick=()=>{
 if(!arteJogo)return;
 invoke("arte_limpar",{chave:arteJogo.chave}).then(()=>{
  todos.filter(x=>x.chave===arteJogo.chave).forEach(x=>x.customCapa=x.customHero=x.customLogo=undefined);
  arteJogo.customCapa=arteJogo.customHero=arteJogo.customLogo=undefined;
  $("arte-msg").textContent="Artes restauradas para o padrão.";
  const k=arteJogo.chave;desenhar();const i=lista.findIndex(x=>x.chave===k);if(i>=0)escolher(i);
 });
};
$("arte-fechar").onclick=()=>modal.hidden=true;
modal.onclick=e=>{if(e.target===modal)modal.hidden=true};
window.addEventListener("keydown",e=>{if(e.key==="Escape"&&!modal.hidden)modal.hidden=true});

const btnArte=el("button","Trocar arte");btnArte.id="btn-arte";btnArte.style.width="100%";btnArte.style.marginBottom="10px";
document.querySelector(".acoes").after(btnArte);
btnArte.onclick=()=>abrirTrocarArte(lista[sel]);

barra();
carregar().catch(e=>{$("nome").textContent="Erro: "+e});
