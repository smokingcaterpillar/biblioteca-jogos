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
barra();
carregar().catch(e=>{$("nome").textContent="Erro: "+e});
