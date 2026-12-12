// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// K5: verifica la pagina de `dei app` en un Edge headless por el protocolo DevTools (sin
// dependencias: Node 22+ trae WebSocket y fetch). Revisa errores de consola en las cinco vistas,
// nombres accesibles, foco visible con el teclado y juega "Coadd 10" con las flechas hasta perder
// (el record tiene que quedar guardado en la carpeta de datos). Escribe capturas y un resumen JSON.
// Uso: node scripts/k5-verificar-ui.mjs <url-base> <carpeta-salida> [<msedge.exe>]
// El puerto de DevTools es el 4189 (rango de K5). Solo mata el Edge que lanzo (por PID).

import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [base, salida, edge = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"] = process.argv.slice(2);
if (!base || !salida) { console.error("uso: node k5-verificar-ui.mjs <url-base> <carpeta-salida> [msedge.exe]"); process.exit(2); }
const PUERTO = 4189;
const pausa = ms => new Promise(r => setTimeout(r, ms));
const resumen = { errores_consola: [], vistas: {}, juego: {}, accesibilidad: {} };

const perfil = mkdtempSync(join(tmpdir(), "k5-edge-"));
const hijo = spawn(edge, ["--headless=new", "--disable-gpu", `--remote-debugging-port=${PUERTO}`, `--user-data-dir=${perfil}`,
  "--window-size=1280,1500", "about:blank"], { stdio: "ignore" });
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
  const evaluar = async expresion => (await cdp("Runtime.evaluate", { expression: expresion, awaitPromise: true, returnByValue: true })).result?.result?.value;
  const foto = async nombre => {
    const r = await cdp("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(salida, nombre), Buffer.from(r.result.data, "base64"));
  };
  const ir = async vista => { await evaluar(`location.hash = "#${vista}"`); await pausa(1200); };
  await cdp("Runtime.enable"); await cdp("Page.enable");
  await cdp("Emulation.setDeviceMetricsOverride", { width: 1280, height: 1500, deviceScaleFactor: 1, mobile: false });
  await cdp("Page.navigate", { url: base }); await pausa(2500);

  // 1. Cada vista se muestra y es la unica visible.
  for (const v of ["inicio", "crear", "red", "parte", "chat"]) {
    await ir(v);
    resumen.vistas[v] = await evaluar(`[...document.querySelectorAll("[data-vista]")].filter(s => !s.hidden).map(s => s.dataset.vista).join(",")`);
  }

  // 2. Nombres accesibles de todos los controles (incluidos los de vistas ocultas).
  resumen.accesibilidad.sin_nombre = await evaluar(`[...document.querySelectorAll("button,input,textarea,select,a[href]")].filter(e => {
    const nombre = e.getAttribute("aria-label") || (e.labels && e.labels.length) || e.textContent.trim() || e.getAttribute("title");
    return !nombre;
  }).map(e => e.id || e.outerHTML.slice(0, 60))`);
  resumen.accesibilidad.imagenes_sin_alt = await evaluar(`[...document.querySelectorAll("img:not([alt])")].length`);
  resumen.accesibilidad.simbolos_decorativos_aria_hidden = await evaluar(`document.querySelector(".simbolos").getAttribute("aria-hidden") === "true" && getComputedStyle(document.querySelector(".simbolos")).pointerEvents === "none"`);
  await ir("inicio");
  resumen.accesibilidad.fondo = await evaluar(`getComputedStyle(document.body).backgroundColor`);
  await ir("chat");
  resumen.accesibilidad.fondo_chat = await evaluar(`getComputedStyle(document.body).backgroundColor`);
  resumen.accesibilidad.simbolos_en_chat = await evaluar(`getComputedStyle(document.querySelector(".simbolos")).display`);

  // 3. Foco visible: con Tab, cada control enfocado tiene un contorno (outline) distinto de none.
  await ir("inicio");
  await evaluar(`document.activeElement.blur(); window.scrollTo(0, 0)`);
  const sinContorno = [];
  for (let i = 0; i < 14; i++) {
    await cdp("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    await cdp("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
    const r = await evaluar(`(() => { const e = document.activeElement; const s = getComputedStyle(e); return { id: e.id || e.tagName, ok: s.outlineStyle !== "none" && parseFloat(s.outlineWidth) >= 2 }; })()`);
    if (!r.ok) sinContorno.push(r.id);
  }
  // BODY aparece cuando el ciclo de Tab sale de la pagina (barra del navegador): no es un control.
  resumen.accesibilidad.foco_sin_contorno = sinContorno.filter(x => x !== "BODY");
  await foto("a11y-foco.png");

  // 4. "Coadd 10": se juega con las flechas hasta perder las 3 vidas; el record queda guardado.
  await ir("parte");
  await evaluar(`document.getElementById("juego-tarjeta").hidden = false; document.getElementById("j-ini").click()`);
  const tecla = (tipo, key) => cdp("Input.dispatchKeyEvent", { type: tipo, key, code: key, windowsVirtualKeyCode: key === "ArrowLeft" ? 37 : 39 });
  let fotoHecha = false;
  resumen.juego.partidas = [];
  // Dos partidas: una "tonta" (barre de lado a lado, pierde las 3 vidas) y una que busca el numero
  // que suma 10 con el del bloque (lee el estado de `data-*` del canvas) hasta llegar a 20 puntos.
  const estado = () => evaluar(`(() => { const c = document.getElementById("juego"); return { mio: +c.dataset.mio, x: +c.dataset.x, caen: JSON.parse(c.dataset.caen), puntos: +document.getElementById("j-puntos").textContent, vidas: +document.getElementById("j-vidas").textContent }; })()`);
  let dir = null;
  const mover = async d => { if (d === dir) return; if (dir) await tecla("keyUp", dir); dir = d; if (d) await tecla("keyDown", d); };
  for (let t = 0; t < 40; t++) { // tonta
    await mover(t % 2 ? "ArrowRight" : "ArrowLeft"); await pausa(400);
    const e = await estado(); if (!fotoHecha && t === 6) { await foto("08-juego.png"); fotoHecha = true; }
    if (e.vidas <= 0) break;
  }
  await mover(null);
  resumen.juego.partidas.push((await estado()).puntos);
  // El bot es simple y a veces choca con un numero malo: hasta 4 intentos para llegar a 10 puntos.
  for (let intento = 0; intento < 4; intento++) {
  await evaluar(`document.getElementById("j-ini").click()`);
  for (let t = 0; t < 600; t++) { // lista
    const e = await estado();
    if (e.vidas <= 0 || e.puntos >= 20) break;
    const buenos = e.caen.filter(c => c[0] + e.mio === 10 && c[2] < 340).sort((a, b) => b[2] - a[2]);
    const malos = e.caen.filter(c => c[0] + e.mio !== 10 && c[2] > 200 && Math.abs(c[1] + 15 - (e.x + 22)) < 50);
    const objetivo = buenos[0] ? buenos[0][1] + 15 - 22 : null;
    if (objetivo === null || malos.length && !buenos[0]) await mover(null);
    else await mover(Math.abs(objetivo - e.x) < 6 ? null : objetivo < e.x ? "ArrowLeft" : "ArrowRight");
    await pausa(60);
  }
    await mover(null);
    if ((await estado()).puntos >= 10) break;
    resumen.juego.partidas.push((await estado()).puntos);
  }
  await mover(null);
  const fin = await estado();
  resumen.juego.partidas.push(fin.puntos); resumen.juego.ultimo = fin;
  // Si no perdio, se deja de jugar: al perder (o con 20 puntos) se corta con "Jugar" otra vez no hace falta; el record se guarda al perder.
  if (fin.vidas > 0) { await evaluar(`document.getElementById("j-ini").click()`); }
  // 5. Chat: "Retomar" tras un corte a mitad de respuesta y "resumen" apagado. /v1 se simula
  // (la app de prueba no tiene red): el resto de la API es la real.
  await ir("chat");
  await evaluar("(" + (() => {
    window.__v1 = []; window.__prep = []; window.__modo = "corte"; const real = window.fetch.bind(window);
    window.fetch = (u, o) => {
      if (typeof u === "string" && u.startsWith("/api/conversaciones/preparar")) window.__prep.push(JSON.parse(o.body));
      if (typeof u === "string" && u.startsWith("/v1/chat/completions")) {
        window.__v1.push(JSON.parse(o.body)); const enc = new TextEncoder(), modo = window.__modo;
        const sse = j => enc.encode("data: " + JSON.stringify(j) + "\n\n");
        return Promise.resolve(new Response(new ReadableStream({ start(c) {
          if (modo === "corte") { c.enqueue(sse({ choices: [{ delta: { content: "Había una vez" } }] })); setTimeout(() => c.error(new Error("conexion cortada")), 50); }
          else { c.enqueue(sse({ choices: [{ delta: { content: " un gato." } }] })); c.enqueue(sse({ choices: [{ delta: {}, finish_reason: "stop" }] })); c.enqueue(enc.encode("data: [DONE]\n\n")); c.close(); }
        } }), { status: 200 }));
      }
      return real(u, o);
    };
  }).toString() + ")()");
  await evaluar(`document.getElementById("chat-texto").value = "Contame un cuento"; document.getElementById("chat-enviar").click()`);
  await pausa(1500);
  const corte = await evaluar(`({ retomar_visible: !document.getElementById("chat-retomar").hidden, parcial: [...document.querySelectorAll(".msg-a")].pop()?.textContent })`);
  await foto("10-chat-corte.png");
  await evaluar(`window.__modo = "ok"; document.getElementById("chat-retomar").click()`);
  await pausa(2000);
  const ped = await evaluar(`window.__v1.at(-1).messages.slice(-2)`);
  resumen.chat = {
    corte,
    retomar_oculto_despues: await evaluar(`document.getElementById("chat-retomar").hidden`),
    texto_final: await evaluar(`[...document.querySelectorAll(".msg-a")].pop()?.textContent`),
    historial_reenviado: ped,
    cantidad_de_pedidos: await evaluar(`window.__v1.length`),
  };
  await evaluar(`document.getElementById("aj-resumen").checked = false; document.getElementById("aj-guardar").click()`);
  await pausa(800);
  await evaluar(`document.getElementById("chat-texto").value = "otra"; window.__modo = "ok"; document.getElementById("chat-enviar").click()`);
  await pausa(1500);
  resumen.chat.usar_resumen_en_preparar = await evaluar(`window.__prep.at(-1).usar_resumen`);
  resumen.chat.ajustes_guardados = await evaluar(`fetch("/api/ajustes").then(r => r.json())`);
  await evaluar(`document.getElementById("aj-defecto").click()`); await pausa(800);
  resumen.chat.ajustes_tras_defecto = await evaluar(`fetch("/api/ajustes").then(r => r.json())`);
  resumen.juego.record_pagina = await evaluar(`document.getElementById("j-record").textContent`);
  resumen.juego.record_api = await evaluar(`fetch("/api/record").then(r => r.json())`);
  await foto("09-juego-fin.png");
} finally {
  try { hijo.kill(); } catch { /* ya termino */ }
}
writeFileSync(join(salida, "verificacion-ui.json"), JSON.stringify(resumen, null, 2));
console.log(JSON.stringify(resumen, null, 2));
