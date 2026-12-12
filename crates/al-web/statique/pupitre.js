// Le pupitre d'Autolithe : graphe des briques, détail d'une brique, journal en direct.
// Aucune dépendance : il est servi par le noyau lui-même.

const SVG = "http://www.w3.org/2000/svg";
const $ = (s) => document.querySelector(s);
const el = (tag, attrs = {}, ...enfants) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") e.className = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else e.setAttribute(k, v);
  }
  for (const c of enfants.flat()) if (c != null) e.append(c);
  return e;
};
const svg = (tag, attrs = {}) => {
  const e = document.createElementNS(SVG, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  return e;
};

async function api(chemin, options = {}) {
  const r = await fetch(chemin, {
    headers: { "Content-Type": "application/json" },
    ...options,
    body: options.body ? JSON.stringify(options.body) : undefined,
  });
  const v = await r.json();
  if (!r.ok) throw new Error(v.erreur || r.statusText);
  return v;
}

const couleur = (genre) => getComputedStyle(document.documentElement).getPropertyValue(`--${genre}`).trim() || "#888";

let systeme = { briques: [], liens: [] };
let choisie = null;
let vue = null;

/// Cadre la vue sur toutes les briques, en gardant les proportions de l'écran.
function cadrer(pos) {
  const xs = Object.values(pos).map((p) => p.x), ys = Object.values(pos).map((p) => p.y);
  const marge = 110;
  const r = $("#graphe").getBoundingClientRect();
  let l = Math.max(...xs) - Math.min(...xs) + 2 * marge, h = Math.max(...ys) - Math.min(...ys) + 2 * marge;
  const ratio = r.width / Math.max(r.height, 1);
  if (l / h < ratio) l = h * ratio; else h = l / ratio;
  const cx = (Math.max(...xs) + Math.min(...xs)) / 2, cy = (Math.max(...ys) + Math.min(...ys)) / 2;
  vue = { x: cx - l / 2, y: cy - h / 2, l, h };
}

// ---------- Le graphe (niveaux 0 et 1) ----------

function placer(briques) {
  const pos = {};
  const racine = briques.find((b) => b.racine);
  const autres = briques.filter((b) => !b.racine);
  if (racine) pos[racine.nom] = { x: 0, y: 0 };
  // Les agents sur un cercle intérieur, les autres briques autour.
  const anneaux = [autres.filter((b) => b.genre === "agent"), autres.filter((b) => b.genre !== "agent")];
  anneaux.forEach((anneau, i) => {
    const rayon = i === 0 ? 170 : 330;
    anneau.forEach((b, j) => {
      const a = (2 * Math.PI * j) / Math.max(anneau.length, 1) - Math.PI / 2 + i * 0.4;
      pos[b.nom] = { x: rayon * Math.cos(a), y: rayon * Math.sin(a) };
    });
  });
  return pos;
}

function dessiner() {
  const g = $("#graphe");
  g.replaceChildren();
  const pos = placer(systeme.briques);
  if (!vue && systeme.briques.length) cadrer(pos);
  if (vue) g.setAttribute("viewBox", `${vue.x} ${vue.y} ${vue.l} ${vue.h}`);
  const defs = svg("defs");
  const fleche = svg("marker", { id: "fleche", viewBox: "0 0 10 10", refX: 22, refY: 5, markerWidth: 7, markerHeight: 7, orient: "auto-start-reverse" });
  fleche.append(svg("path", { d: "M0,0 L10,5 L0,10 z", fill: "#8a94a6" }));
  defs.append(fleche);
  g.append(defs);

  // Les topics d'une même paire de briques sont regroupés en une flèche.
  const paires = new Map();
  for (const l of systeme.liens) {
    if (l.sorte === "contient") {
      const a = pos[l.de], b = pos[l.vers];
      if (a && b) g.append(svg("line", { class: "lien contient", x1: a.x, y1: a.y, x2: b.x, y2: b.y }));
    } else {
      const cle = `${l.de}→${l.vers}`;
      paires.set(cle, [...(paires.get(cle) || []), l.topic]);
    }
  }
  for (const [cle, topics] of paires) {
    const [de, vers] = cle.split("→");
    const a = pos[de], b = pos[vers];
    if (!a || !b) continue;
    const mx = (a.x + b.x) / 2, my = (a.y + b.y) / 2;
    const dx = b.x - a.x, dy = b.y - a.y;
    const c = { x: mx - dy * 0.25, y: my + dx * 0.25 };
    const chemin = svg("path", { class: "lien topic", d: `M${a.x},${a.y} Q${c.x},${c.y} ${b.x},${b.y}`, "marker-end": "url(#fleche)" });
    const titre = svg("title");
    titre.textContent = `${de} → ${vers}\n${topics.join("\n")}`;
    chemin.append(titre);
    g.append(chemin);
  }

  for (const b of systeme.briques) {
    const p = pos[b.nom];
    const n = svg("g", { class: `noeud${choisie === b.nom ? " choisi" : ""}`, transform: `translate(${p.x},${p.y})` });
    n.append(svg("circle", { r: b.racine ? 34 : 24, fill: couleur(b.genre) }));
    const t = svg("text", { y: b.racine ? 52 : 40 });
    t.textContent = b.nom;
    const s = svg("text", { class: "sous", y: b.racine ? 66 : 54 });
    s.textContent = b.role ? b.role.split(":")[0] : `${b.genre} ${b.version}`;
    const titre = svg("title");
    titre.textContent = b.description;
    n.append(t, s, titre);
    n.addEventListener("click", (e) => { e.stopPropagation(); ouvrir(b.nom); });
    g.append(n);
  }
}

function navigation() {
  const g = $("#graphe");
  g.addEventListener("wheel", (e) => {
    e.preventDefault();
    if (!vue) return;
    const f = e.deltaY > 0 ? 1.12 : 1 / 1.12;
    const r = g.getBoundingClientRect();
    const px = vue.x + ((e.clientX - r.left) / r.width) * vue.l;
    const py = vue.y + ((e.clientY - r.top) / r.height) * vue.h;
    vue = { x: px - (px - vue.x) * f, y: py - (py - vue.y) * f, l: vue.l * f, h: vue.h * f };
    g.setAttribute("viewBox", `${vue.x} ${vue.y} ${vue.l} ${vue.h}`);
  }, { passive: false });
  let depart = null;
  g.addEventListener("pointerdown", (e) => { if (!vue) return; depart = { x: e.clientX, y: e.clientY, v: { ...vue } }; g.classList.add("glisse"); });
  window.addEventListener("pointerup", () => { depart = null; g.classList.remove("glisse"); });
  window.addEventListener("pointermove", (e) => {
    if (!depart) return;
    const r = g.getBoundingClientRect();
    vue.x = depart.v.x - ((e.clientX - depart.x) / r.width) * vue.l;
    vue.y = depart.v.y - ((e.clientY - depart.y) / r.height) * vue.h;
    g.setAttribute("viewBox", `${vue.x} ${vue.y} ${vue.l} ${vue.h}`);
  });
}

// ---------- Une brique (niveau 2) ----------

function exemple(schema) {
  if (!schema) return null;
  if (schema.enum) return schema.enum[0];
  if (schema.oneOf) return exemple(schema.oneOf[0]);
  if (schema.anyOf) return null;
  switch (schema.type) {
    case "object": return Object.fromEntries(Object.entries(schema.properties || {}).map(([k, v]) => [k, exemple(v)]));
    case "array": return [];
    case "string": return "";
    case "integer": case "number": return 0;
    case "boolean": return false;
    default: return null;
  }
}

function rapport(r) {
  const bloc = el("div");
  const parcourir = (r, marge) => {
    bloc.append(el("div", { style: `margin-left:${marge}rem;font-weight:600;margin-top:.4rem` }, r.nom || r.chemin));
    for (const e of r.etapes) {
      bloc.append(el("div", { class: "etape", style: `margin-left:${marge}rem` },
        el("span", {}, e.etape), el("span", { class: e.statut }, e.statut)));
      for (const p of e.problemes) bloc.append(el("pre", { style: `margin-left:${marge}rem` }, `${p.code} ${p.message}`));
    }
    for (const s of r.sous_briques || []) parcourir(s, marge + 1);
  };
  parcourir(r, 0);
  return bloc;
}

async function ouvrir(nom) {
  choisie = nom;
  history.replaceState(null, "", `#${encodeURIComponent(nom)}`);
  dessiner();
  $("#fil").replaceChildren(el("a", { onclick: () => { choisie = null; dessiner(); vider(); } }, "système"), " / ", nom);
  const panneau = $("#detail");
  panneau.replaceChildren(el("p", { class: "vide" }, "Chargement…"));
  let d;
  try { d = await api(`/api/briques/${encodeURIComponent(nom)}`); } catch (e) { panneau.replaceChildren(el("pre", {}, e.message)); return; }
  const m = d.manifeste;
  const resultatVerif = el("div");
  const boutonVerif = el("button", { class: "principal", onclick: async () => {
    boutonVerif.disabled = true; boutonVerif.textContent = "Vérification…";
    try { resultatVerif.replaceChildren(rapport(await api(`/api/briques/${nom}/verifier`, { method: "POST" }))); }
    catch (e) { resultatVerif.replaceChildren(el("pre", {}, e.message)); }
    boutonVerif.disabled = false; boutonVerif.textContent = "Vérifier";
  } }, "Vérifier");

  const fonctions = d.fonctions.map((f) => {
    const zone = el("textarea", {}, JSON.stringify(exemple(f.entree), null, 2));
    const sortie = el("pre", { hidden: "" });
    return el("div", { class: "fonction" },
      el("div", { class: "nom" }, `${f.nom}()`),
      zone,
      el("button", { onclick: async () => {
        sortie.hidden = false; sortie.textContent = "…";
        try {
          const entree = JSON.parse(zone.value);
          sortie.textContent = JSON.stringify(await api(`/api/briques/${nom}/executer`, { method: "POST", body: { fonction: f.nom, entree } }), null, 2);
        } catch (e) { sortie.textContent = e.message; }
      } }, "Exécuter"),
      sortie);
  });

  const apercu = el("pre", { hidden: "" });
  const fichiers = el("ul", { class: "fichiers" }, (d.fichiers || []).map((f) => el("li", { onclick: async () => {
    apercu.hidden = false; apercu.textContent = "…";
    try { apercu.textContent = await api(`/api/briques/${nom}/fichier?chemin=${encodeURIComponent(f)}`); } catch (e) { apercu.textContent = e.message; }
  } }, f)));

  const puces = (liste) => liste.length ? liste.map((x) => el("span", { class: "puce" }, x)) : el("span", { class: "puce" }, "aucun");
  panneau.replaceChildren(...[
    el("h2", {}, m.brique.nom),
    el("div", {}, el("span", { class: "badge", style: `border-color:${couleur(m.brique.genre)};color:${couleur(m.brique.genre)}` }, m.brique.genre), el("span", { class: "badge" }, `v${m.brique.version}`)),
    el("p", {}, m.brique.description),
    boutonVerif, resultatVerif,
    m.harnais ? [el("h4", {}, "Harnais"), el("p", {}, m.harnais.role), el("div", {}, puces(m.harnais.outils))] : null,
    d.contrat ? [el("h4", {}, "Contrat (tuyaux)"), el("pre", {}, d.contrat)] : null,
    fonctions.length ? [el("h4", {}, "Fonctions"), fonctions] : null,
    el("h4", {}, "Topics publiés"), el("div", {}, puces(m.topics.publie)),
    el("h4", {}, "Topics écoutés"), el("div", {}, puces(m.topics.ecoute)),
    el("h4", {}, "Droits"),
    el("div", {}, "fichiers : ", puces(m.droits.fichiers)), el("div", {}, "réseau : ", puces(m.droits.reseau)), el("div", {}, "secrets : ", puces(m.droits.secrets)),
    el("h4", {}, "Fichiers"), fichiers, apercu,
  ].flat(Infinity).filter((x) => x != null));
  rafraichirJournal(true);
}

function vider() {
  history.replaceState(null, "", location.pathname);
  $("#fil").replaceChildren();
  $("#detail").replaceChildren(el("div", { class: "vide" }, el("h2", {}, "Le système"), el("p", {}, `${systeme.briques.length} briques, ${systeme.liens.filter((l) => l.sorte === "topic").length} liens de topics.`)));
  rafraichirJournal(true);
}

// ---------- Le journal (en direct) ----------

let dernier = 0;
let evenements = [];

const classeTopic = (t) => /echou|refus|abandon/.test(t) ? "t-echec" : `t-${t.split(".")[0]}`;

function afficherJournal() {
  const filtre = $("#filtre-brique").checked && choisie;
  const liste = evenements.filter((e) => !filtre || e.source === choisie).slice(-300).reverse();
  $("#journal").replaceChildren(...liste.map((e) => {
    const detail = el("pre", { hidden: "" }, JSON.stringify(e.donnees, null, 2));
    return el("li", { onclick: () => { detail.hidden = !detail.hidden; } },
      el("span", { class: "id" }, `#${e.id}`),
      el("span", { class: "heure" }, e.horodatage.slice(11, 19)),
      el("span", { class: classeTopic(e.topic) }, e.topic),
      el("span", { class: "source" }, `[${e.source}]`),
      detail);
  }));
}

async function rafraichirJournal(seulementAffichage = false) {
  if (!seulementAffichage) {
    try {
      const nouveaux = dernier ? await api(`/api/journal?apres=${dernier}&limite=200`) : await api("/api/journal?limite=200");
      if (nouveaux.length) {
        evenements.push(...nouveaux);
        dernier = nouveaux[nouveaux.length - 1].id;
        // Une brique créée ou modifiée change le système : on redessine.
        if (nouveaux.some((e) => /^brique\.(creee|verifiee|modifiee)$/.test(e.topic))) await chargerSysteme();
      }
    } catch { /* le noyau redémarre : on réessaie au prochain tour */ }
  }
  afficherJournal();
}

async function chargerSysteme() {
  systeme = await api("/api/systeme");
  dessiner();
}

// ---------- Les intentions ----------

$("#intention").addEventListener("submit", async (e) => {
  e.preventDefault();
  const champ = $("#texte-intention");
  const etat = $("#etat-intention");
  if (!champ.value.trim()) return;
  etat.textContent = "envoi…";
  try {
    await api("/api/intentions", { method: "POST", body: { intention: champ.value } });
    etat.textContent = "confiée aux agents : suivez le journal";
    champ.value = "";
  } catch (err) { etat.textContent = `refusée : ${err.message}`; }
});
$("#filtre-brique").addEventListener("change", afficherJournal);
$("#graphe").addEventListener("click", () => { if (choisie) { choisie = null; dessiner(); vider(); } });

navigation();
await chargerSysteme();
const ancre = decodeURIComponent(location.hash.slice(1));
if (ancre && systeme.briques.some((b) => b.nom === ancre)) await ouvrir(ancre); else vider();
await rafraichirJournal();
setInterval(rafraichirJournal, 1500);
