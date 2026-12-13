// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// K6: verifica la apariencia, el contraste, la importacion/exportacion y el chat del anfitrion de
// la pagina de `dei app` en un Edge headless por DevTools (sin dependencias: Node 22+).
//  - Contraste WCAG de todo el texto visible en Claro y Oscuro, en las 5 vistas, calculado con
//    los colores calculados por el navegador (fondo efectivo compuesto + opacidad). Minimo >= 4,5.
//  - Personalizado (color y con imagen): capturas y el color de texto elegido.
//  - Controles reales: engranaje, tema, fuente y tamano; se guardan en el servidor.
//  - Exportar (descarga, sin selector de carpeta) e importar un Markdown editado a mano.
//  - Con `--chat`: una pregunta real por la pagina contra la red del anfitrion (streaming por /v1).
// Uso: node scripts/k6-verificar-ui.mjs <url-base> <carpeta-salida> <msedge.exe> [--chat]
// DevTools en el puerto 4189 (rango de K6). Solo mata el Edge que lanzo (por PID).

import { spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { crc32, deflateSync } from "node:zlib";

const args = process.argv.slice(2).filter(a => !a.startsWith("--"));
const conChat = process.argv.includes("--chat");
const [base, salida, edge = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"] = args;
if (!base || !salida) { console.error("uso: node k6-verificar-ui.mjs <url-base> <carpeta-salida> [msedge.exe] [--chat]"); process.exit(2); }
mkdirSync(salida, { recursive: true });
const PUERTO = 4189;
const pausa = ms => new Promise(r => setTimeout(r, ms));
const resumen = { errores_consola: [], contraste: {}, personalizado: {}, controles: {}, exportar_importar: {}, chat: null };
const VISTAS = ["inicio", "crear", "red", "parte", "chat"];

// PNG de 480x320 (degradado azul-violeta con una diagonal clara), hecho a mano: no hay dependencias.
function pngDePrueba() {
  const W = 480, H = 320, crudo = Buffer.alloc((W * 3 + 1) * H);
  for (let y = 0; y < H; y++) {
    crudo[y * (W * 3 + 1)] = 0;
    for (let x = 0; x < W; x++) {
      const o = y * (W * 3 + 1) + 1 + x * 3, d = Math.abs(x / W * 320 - y) < 14 ? 120 : 0;
      crudo[o] = Math.min(255, 40 + x / 4 + d); crudo[o + 1] = Math.min(255, 60 + y / 3 + d); crudo[o + 2] = Math.min(255, 150 + x / 8 + d);
    }
  }
  const trozo = (tipo, datos) => {
    const t = Buffer.concat([Buffer.from(tipo), datos]), l = Buffer.alloc(4), c = Buffer.alloc(4);
    l.writeUInt32BE(datos.length); c.writeUInt32BE(crc32(t)); return Buffer.concat([l, t, c]);
  };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(W, 0); ihdr.writeUInt32BE(H, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), trozo("IHDR", ihdr), trozo("IDAT", deflateSync(crudo)), trozo("IEND", Buffer.alloc(0))]);
}

// Se evalua en la pagina: contraste del texto visible. Devuelve minimo, cantidad y los peores.
const MEDIR = `(() => {
  const num = c => c.match(/[\\d.]+/g).map(Number);
  const parse = c => { const v = num(c); return { r: v[0], g: v[1], b: v[2], a: v[3] === undefined ? 1 : v[3] }; };
  const mezcla = (f, b, a) => ({ r: f.r * a + b.r * (1 - a), g: f.g * a + b.g * (1 - a), b: f.b * a + b.b * (1 - a) });
  const lin = v => { v /= 255; return v <= .03928 ? v / 12.92 : Math.pow((v + .055) / 1.055, 2.4); };
  const lum = c => .2126 * lin(c.r) + .7152 * lin(c.g) + .0722 * lin(c.b);
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + .05) / (Math.min(x, y) + .05); };
  const fondo = el => {
    const capas = [];
    for (let e = el; e; e = e.parentElement) { const c = parse(getComputedStyle(e).backgroundColor); if (c.a > 0) capas.push(c); if (c.a >= 1) break; }
    let b = { r: 255, g: 255, b: 255 };
    for (let i = capas.length - 1; i >= 0; i--) b = mezcla(capas[i], b, capas[i].a);
    return b;
  };
  const opacidad = el => { let o = 1; for (let e = el; e; e = e.parentElement) o *= parseFloat(getComputedStyle(e).opacity); return o; };
  const visibles = [...document.querySelectorAll("main *, header *")].filter(e => {
    if (["SCRIPT", "STYLE", "OPTION", "CANVAS", "SVG", "PATH", "CIRCLE", "LEGEND"].includes(e.tagName.toUpperCase())) return false;
    if (e.closest("[hidden],.solo-lectores,.simbolos")) return false;
    const s = getComputedStyle(e); if (s.visibility === "hidden" || s.display === "none" || !e.getClientRects().length) return false;
    const propio = [...e.childNodes].some(n => n.nodeType === 3 && n.textContent.trim());
    return propio || ["INPUT", "TEXTAREA", "SELECT"].includes(e.tagName);
  });
  const filas = visibles.filter(e => !(e.tagName === "INPUT" && ["checkbox", "radio", "range", "color", "file"].includes(e.type))).map(e => {
    const f = parse(getComputedStyle(e).color), b = fondo(e), a = f.a * opacidad(e);
    const r = ratio(mezcla(f, b, a), b);
    return { r, id: e.id || e.className || e.tagName, texto: (e.textContent || e.value || "").trim().slice(0, 28), desactivado: !!e.closest(":disabled") };
  });
  const activas = filas.filter(x => !x.desactivado);
  return { n: filas.length, minimo: Math.min(...activas.map(x => x.r)), minimo_desactivados: Math.min(...filas.filter(x => x.desactivado).map(x => x.r), 99),
    peores: filas.sort((a, b) => a.r - b.r).slice(0, 4).map(x => ({ ...x, r: +x.r.toFixed(2) })) };
})()`;

const perfil = mkdtempSync(join(tmpdir(), "k6-edge-"));
const descargas = mkdtempSync(join(tmpdir(), "k6-desc-"));
const hijo = spawn(edge, ["--headless=new", "--disable-gpu", `--remote-debugging-port=${PUERTO}`, `--user-data-dir=${perfil}`,
  "--window-size=1280,1400", "about:blank"], { stdio: "ignore" });
let cdp;
try {
  let objetivos;
  for (let i = 0; i < 50; i++) {
    try { objetivos = await (await fetch(`http://127.0.0.1:${PUERTO}/json/list`)).json(); if (objetivos.some(o => o.type === "page")) break; } catch { /* aun no */ }
    await pausa(200);
  }
  const pagina = objetivos.find(o => o.type === "page");
  const ws = new WebSocket(pagina.webSocketDebuggerUrl);
  await new Promise((ok, mal) => { ws.onopen = ok; ws.onerror = mal; });
  let id = 0; const espera = new Map();
  ws.onmessage = m => {
    const d = JSON.parse(m.data);
    if (d.id && espera.has(d.id)) { espera.get(d.id)(d); espera.delete(d.id); }
    else if (d.method === "Runtime.exceptionThrown") resumen.errores_consola.push(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text);
    else if (d.method === "Runtime.consoleAPICalled" && d.params.type === "error") resumen.errores_consola.push(d.params.args.map(a => a.value ?? a.description).join(" "));
  };
  cdp = (metodo, params = {}) => new Promise(ok => { const i = ++id; espera.set(i, ok); ws.send(JSON.stringify({ id: i, method: metodo, params })); });
  const evaluar = async expresion => {
    const r = (await cdp("Runtime.evaluate", { expression: expresion, awaitPromise: true, returnByValue: true })).result;
    if (r?.exceptionDetails) throw new Error("en la pagina: " + (r.exceptionDetails.exception?.description ?? r.exceptionDetails.text));
    return r?.result?.value;
  };
  const foto = async nombre => { const r = await cdp("Page.captureScreenshot", { format: "png" }); writeFileSync(join(salida, nombre), Buffer.from(r.result.data, "base64")); };
  const ir = async vista => { await evaluar(`location.hash = "#${vista}"`); await pausa(900); };
  const recargar = async () => { await cdp("Page.reload"); await pausa(2500); };
  const post = (ruta, cuerpo) => evaluar(`fetch(${JSON.stringify(ruta)}, {method: "POST", headers: {"Content-Type": "application/json"}, body: ${JSON.stringify(JSON.stringify(cuerpo))}}).then(async r => ({ok: r.ok, ...(await r.json().catch(() => ({})))}))`);
  const apariencia = async a => { const j = await post("/api/apariencia", a); if (!j.ok) throw new Error("apariencia rechazada: " + JSON.stringify(j)); await recargar(); };
  const estandar = { fondo: "#D6D6D1", acento: "#0F766E", oscurecer: 40, fuente: "sistema", tamano: "normal" };
  await cdp("Runtime.enable"); await cdp("Page.enable"); await cdp("DOM.enable");
  await cdp("Emulation.setDeviceMetricsOverride", { width: 1280, height: 1400, deviceScaleFactor: 1, mobile: false });
  await cdp("Page.navigate", { url: base }); await pausa(2500);

  // 0. Chat del anfitrion por la pagina (antes de cambiar nada, para que la conversacion exista en las capturas).
  if (conChat) {
    await ir("chat");
    resumen.chat = { anfitrion_chat: await evaluar(`fetch("/api/estado").then(r => r.json()).then(j => j.anfitrion_chat)`) };
    await evaluar(`document.getElementById("chat-texto").value = "Nombra tres colores en una sola linea."; document.getElementById("chat-enviar").click()`);
    for (let i = 0; i < 360; i++) {
      await pausa(500);
      const listo = await evaluar(`!document.getElementById("chat-enviar").disabled && ([...document.querySelectorAll(".msg-a")].pop()?.textContent || "").length > 0`);
      if (listo) break;
    }
    await pausa(1500);
    Object.assign(resumen.chat, await evaluar(`({ respuesta: [...document.querySelectorAll(".msg-a")].pop()?.textContent,
      aviso: document.getElementById("msg-chat").textContent, mensajes: document.querySelectorAll("#chat > div").length, tok: document.getElementById("chat-tok").textContent })`));
    resumen.chat.conversaciones = await evaluar(`fetch("/api/conversaciones").then(r => r.json()).then(l => l.map(c => ({ titulo: c.titulo, turnos: c.turnos, origen: c.origen })))`);
    await foto("k6-00-chat-anfitrion.png");
  }

  // 1. Contraste en Claro y Oscuro, 5 vistas, con el panel de Apariencia abierto.
  for (const tema of ["claro", "oscuro"]) {
    await apariencia({ tema, ...estandar });
    resumen.contraste[tema] = { vistas: {}, minimo: 99, tema_aplicado: await evaluar(`document.documentElement.dataset.tema`),
      fondo_cuerpo: await evaluar(`getComputedStyle(document.body).backgroundColor`) };
    await evaluar(`document.getElementById("panel-apar").hidden = false`);
    for (const v of VISTAS) {
      await ir(v);
      // Se abren los plegables para medir tambien su texto.
      await evaluar(`document.querySelectorAll("details").forEach(d => d.open = true); document.getElementById("ajustes").hidden = false; document.getElementById("panel-parte").hidden = false`);
      await pausa(300);
      const m = await evaluar(MEDIR);
      resumen.contraste[tema].vistas[v] = m;
      resumen.contraste[tema].minimo = Math.min(resumen.contraste[tema].minimo, m.minimo);
      await foto(`k6-${tema}-${v}.png`);
    }
    resumen.contraste[tema].simbolos = await evaluar(`getComputedStyle(document.querySelector(".simbolos span")).color`);
    await ir("inicio");
    resumen.contraste[tema].tarjeta = await evaluar(`getComputedStyle(document.querySelector(".tarjeta")).backgroundColor`);
    resumen.contraste[tema].fondo_inicio = await evaluar(`getComputedStyle(document.body).backgroundColor`);
  }

  // 2. Personalizado: color solido (se mide) y luego con imagen propia (capturas + texto elegido).
  await apariencia({ tema: "personalizado", fondo: "#203040", acento: "#CC3366", oscurecer: 40, fuente: "sistema", tamano: "normal" });
  await evaluar(`document.getElementById("panel-apar").hidden = false`);
  resumen.personalizado.solido = { texto_sobre_fondo: await evaluar(`getComputedStyle(document.documentElement).getPropertyValue("--sobre-fondo")`), vistas: {} };
  for (const v of ["inicio", "chat"]) { await ir(v); resumen.personalizado.solido.vistas[v] = await evaluar(MEDIR); await foto(`k6-personalizado-${v}.png`); }
  const png = pngDePrueba();
  const sub = await evaluar(`fetch("/api/apariencia/imagen", {method: "POST", headers: {"Content-Type": "image/png"}, body: Uint8Array.from(atob("${png.toString("base64")}"), c => c.charCodeAt(0))}).then(async r => ({ok: r.ok, ...(await r.json())}))`);
  resumen.personalizado.subida = { ok: sub.ok, imagen: sub.imagen };
  await post("/api/apariencia", { tema: "personalizado", fondo: "#203040", acento: "#CC3366", oscurecer: 45, fuente: "sistema", tamano: "normal" });
  await recargar();
  await evaluar(`document.getElementById("panel-apar").hidden = false`);
  await ir("inicio"); await pausa(800);
  resumen.personalizado.con_imagen = await evaluar(`({ data_imagen: document.documentElement.dataset.imagen,
    pseudo_visible: getComputedStyle(document.body, "::before").display, imagen_css: getComputedStyle(document.documentElement).getPropertyValue("--imagen").slice(0, 40),
    texto_sobre_fondo: getComputedStyle(document.documentElement).getPropertyValue("--sobre-fondo"), simbolos: getComputedStyle(document.querySelector(".simbolos")).display,
    imagen_cargada: fetch("/api/apariencia/imagen").then(r => r.headers.get("content-type")) })`);
  resumen.personalizado.con_imagen.imagen_cargada = await evaluar(`fetch("/api/apariencia/imagen").then(r => r.headers.get("content-type"))`);
  await foto("k6-personalizado-imagen-inicio.png");
  for (const v of ["red", "chat"]) { await ir(v); await foto(`k6-personalizado-imagen-${v}.png`); }

  // 3. Controles reales: engranaje, tema, fuente y tamano (se guardan en el servidor).
  await apariencia({ tema: "claro", ...estandar });
  await evaluar(`document.getElementById("eng-apar").click()`);
  resumen.controles.panel_visible = await evaluar(`!document.getElementById("panel-apar").hidden && document.getElementById("eng-apar").getAttribute("aria-expanded")`);
  await evaluar(`document.querySelector("input[name=apar-tema][value=oscuro]").click()`); await pausa(900);
  await evaluar(`(() => { const s = document.getElementById("apar-fuente"); s.value = "mono"; s.dispatchEvent(new Event("input")); const t = document.getElementById("apar-tamano"); t.value = "muy-grande"; t.dispatchEvent(new Event("input")); })()`);
  await pausa(900);
  resumen.controles.aplicado = await evaluar(`({ tema: document.documentElement.dataset.tema, tamano_html_px: getComputedStyle(document.documentElement).fontSize, fuente: getComputedStyle(document.body).fontFamily.slice(0, 40) })`);
  resumen.controles.guardado = await evaluar(`fetch("/api/apariencia").then(r => r.json())`);
  await ir("inicio"); await foto("k6-panel-oscuro-mono-muy-grande.png");
  await recargar();
  resumen.controles.tras_recargar = await evaluar(`({ tema: document.documentElement.dataset.tema, tamano: document.documentElement.dataset.tamano, radio: document.querySelector("input[name=apar-tema]:checked").value })`);
  await apariencia({ tema: "claro", ...estandar });
  await post("/api/apariencia/imagen/quitar", {});
  await recargar();

  // 4. Exportar (descarga: sin selector de carpeta) e importar un Markdown editado a mano.
  await cdp("Browser.setDownloadBehavior", { behavior: "allow", downloadPath: descargas });
  await ir("chat");
  await evaluar(`window.showSaveFilePicker = undefined; window.showDirectoryPicker = undefined`);
  const manual = join(descargas, "..", "k6-editado-a-mano.md");
  writeFileSync(manual, "\ufeffNotas que no son parte de la conversacion\r\n\r\n# Viaje a Salta (editado a mano)\r\nFecha: 2026-11-30\r\n\r\n\r\n### usuario:\r\n\r\n\r\n¿Qué llevo en la mochila?\r\n\r\n## ASISTENTE\r\nAbrigo, protector solar\r\n\r\ny agua.\r\n");
  const doc = await cdp("DOM.getDocument", { depth: 1 });
  const nodo = await cdp("DOM.querySelector", { nodeId: doc.result.root.nodeId, selector: "#conv-archivo" });
  await cdp("DOM.setFileInputFiles", { files: [manual], nodeId: nodo.result.nodeId });
  await pausa(1500);
  resumen.exportar_importar.importar = await evaluar(`({ aviso: document.getElementById("msg-conv").textContent, lista: document.getElementById("conv-lista").textContent.includes("Viaje a Salta") })`);
  const l = await evaluar(`fetch("/api/conversaciones").then(r => r.json())`);
  const viaje = l.find(c => c.titulo.startsWith("Viaje a Salta"));
  resumen.exportar_importar.importada = viaje ? await evaluar(`fetch("/api/conversaciones/${viaje.id}").then(r => r.json()).then(c => ({ turnos: c.turnos, creada: c.creada }))`) : null;
  await foto("k6-chat-importada.png");
  const antes = await evaluar(`fetch("/api/conversaciones").then(r => r.json()).then(l => l.length)`);
  if (antes > 0) { await evaluar(`document.getElementById("conv-lista").querySelector("a").click()`); await pausa(800); }
  await evaluar(`document.getElementById("conv-exportar").click()`); await pausa(1200);
  await evaluar(`document.getElementById("conv-exportar-todas").click()`); await pausa(1500);
  const bajados = readdirSync(descargas);
  resumen.exportar_importar.archivos_descargados = bajados;
  resumen.exportar_importar.contenido_ok = bajados.map(f => { const t = readFileSync(join(descargas, f), "utf8"); return { f, empieza_con_titulo: t.startsWith("# "), turnos: (t.match(/\n## (Vos|Coadd)\n/g) || []).length }; });
  // Un archivo que no es una conversacion: el aviso lo dice.
  const basura = join(descargas, "..", "k6-basura.md"); writeFileSync(basura, "esto no tiene titulo ni turnos");
  await cdp("DOM.setFileInputFiles", { files: [basura], nodeId: nodo.result.nodeId }); await pausa(1200);
  resumen.exportar_importar.archivo_invalido = await evaluar(`document.getElementById("msg-conv").textContent`);
} finally {
  try { hijo.kill(); } catch { /* ya termino */ }
}
writeFileSync(join(salida, "verificacion-ui-k6.json"), JSON.stringify(resumen, null, 2));
console.log(JSON.stringify(resumen, null, 2));
const fallos = [];
for (const t of ["claro", "oscuro"]) if (!(resumen.contraste[t]?.minimo >= 4.5)) fallos.push(`contraste ${t}: ${resumen.contraste[t]?.minimo}`);
if (resumen.errores_consola.length) fallos.push("errores de consola: " + resumen.errores_consola.length);
if (conChat && !(resumen.chat?.respuesta?.length > 0 && resumen.chat.anfitrion_chat === true)) fallos.push("el chat del anfitrion no respondio");
if (fallos.length) { console.error("FALLOS: " + fallos.join("; ")); process.exit(1); }
