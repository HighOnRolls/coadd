// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// K7: prueba de punta a punta de Freedoom en la pagina de `dei app`, en un Edge headless por
// DevTools (sin dependencias: Node 22+). Fases (cada una es una corrida; entre "guardar" y
// "recuperar" se reinicia la app):
//   guardar    : baja el modulo si falta, arranca el juego, empieza una partida, la guarda por el menu.
//   recuperar  : arranca el juego de nuevo, abre "Load Game" y carga la partida guardada.
//   pausa      : arranca el juego y espera a que la pagina lo pause sola (la red pasa a "sirviendo");
//                con la bandera `simular` fuerza el estado en la pagina en vez de usar una red real.
// Uso: node scripts/k7-verificar-freedoom.mjs <fase> <url-base> <carpeta-salida> [<msedge.exe>]
// El puerto de DevTools es el 4188 (rango de K7). Solo mata el Edge que lanzo (por PID).

import { spawn } from "node:child_process";
import { mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [fase, base, salida, edge = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe"] = process.argv.slice(2);
if (!fase || !base || !salida) { console.error("uso: node k7-verificar-freedoom.mjs <guardar|recuperar|pausa|pausa-simulada> <url-base> <carpeta-salida> [msedge.exe]"); process.exit(2); }
const PUERTO = 4188;
const pausa = ms => new Promise(r => setTimeout(r, ms));
const resumen = { fase, errores_consola: [], consola_doom: [], pasos: {} };

const perfil = mkdtempSync(join(tmpdir(), "k7-edge-"));
const hijo = spawn(edge, ["--headless=new", "--disable-gpu", `--remote-debugging-port=${PUERTO}`, `--user-data-dir=${perfil}`,
  "--window-size=1100,1300", "about:blank"], { stdio: "ignore" });
try {
  let objetivos;
  for (let i = 0; i < 50; i++) {
    try { objetivos = await (await fetch(`http://127.0.0.1:${PUERTO}/json/list`)).json(); if (objetivos.some(o => o.type === "page")) break; } catch { /* aun no */ }
    await pausa(200);
  }
  const ws = new WebSocket(objetivos.find(o => o.type === "page").webSocketDebuggerUrl);
  await new Promise((ok, mal) => { ws.onopen = ok; ws.onerror = mal; });
  let id = 0; const espera = new Map();
  ws.onmessage = m => {
    const d = JSON.parse(m.data);
    if (d.id && espera.has(d.id)) { espera.get(d.id)(d); espera.delete(d.id); }
    else if (d.method === "Runtime.exceptionThrown") resumen.errores_consola.push(d.params.exceptionDetails.exception?.description ?? d.params.exceptionDetails.text);
    else if (d.method === "Runtime.consoleAPICalled") {
      const t = d.params.args.map(a => a.value ?? a.description).join(" ");
      if (t.startsWith("[Freedoom]")) resumen.consola_doom.push(t);
      else if (d.params.type === "error") resumen.errores_consola.push(t);
    }
  };
  const cdp = (metodo, params = {}) => new Promise(ok => { const i = ++id; espera.set(i, ok); ws.send(JSON.stringify({ id: i, method: metodo, params })); });
  const evaluar = async expresion => (await cdp("Runtime.evaluate", { expression: expresion, awaitPromise: true, returnByValue: true })).result?.result?.value;
  const foto = async nombre => {
    const r = await cdp("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(salida, nombre), Buffer.from(r.result.data, "base64"));
  };
  const VK = { Escape: 27, Enter: 13, ArrowDown: 40, ArrowUp: 38, ArrowLeft: 37, ArrowRight: 39, Backspace: 8 };
  // Una tecla: baja, se sostiene un par de ticks del juego, sube.
  const tecla = async (key, ms = 140) => {
    const p = { key, code: key.length === 1 ? "Key" + key.toUpperCase() : key, windowsVirtualKeyCode: VK[key] ?? key.toUpperCase().charCodeAt(0) };
    await cdp("Input.dispatchKeyEvent", { type: key.length === 1 ? "keyDown" : "rawKeyDown", ...p, ...(key.length === 1 ? { text: key } : {}) });
    await pausa(ms);
    await cdp("Input.dispatchKeyEvent", { type: "keyUp", ...p });
    await pausa(ms);
  };
  const cuadros = async () => Number(await evaluar(`document.getElementById("fd-canvas").dataset.vivo || 0`));
  const esperarCuadros = async (mas, que) => {
    const ini = await cuadros();
    for (let i = 0; i < 100; i++) { if (await cuadros() >= ini + mas) return true; await pausa(200); }
    throw new Error("el juego no avanzo: " + que);
  };
  const abrirTarjeta = async () => {
    await evaluar(`location.hash = "#parte"`); await pausa(800);
    await evaluar(`(() => { const t = document.getElementById("fd-tarjeta"); t.dataset.auto = "1"; t.hidden = false; fdPantalla(); })()`); await pausa(1200);
  };
  await cdp("Runtime.enable"); await cdp("Page.enable");
  await cdp("Emulation.setDeviceMetricsOverride", { width: 1100, height: 1300, deviceScaleFactor: 1, mobile: false });
  await cdp("Page.navigate", { url: base }); await pausa(2500);
  await abrirTarjeta();

  // Bajada (solo si falta).
  let est = JSON.parse(await evaluar(`fetch("/api/freedoom").then(r => r.text())`));
  resumen.pasos.instalado_al_empezar = est.instalado;
  if (!est.instalado) {
    await foto(`${fase}-1-ofrecer.png`);
    await evaluar(`document.getElementById("fd-bajar").click()`);
    const t0 = Date.now(); let visto = false;
    for (;;) {
      est = JSON.parse(await evaluar(`fetch("/api/freedoom").then(r => r.text())`));
      if (est.estado === "bajando" && !visto && est.bajados > 0) { visto = true; await foto(`${fase}-2-bajando.png`); }
      if (est.instalado || est.estado === "error" || Date.now() - t0 > 420_000) break;
      await pausa(1000);
    }
    resumen.pasos.bajada = { instalado: est.instalado, estado: est.estado, error: est.error, segundos: Math.round((Date.now() - t0) / 1000) };
    if (!est.instalado) throw new Error("la bajada no termino: " + JSON.stringify(est));
    await pausa(1500);
  }
  await foto(`${fase}-3-listo.png`);

  const arrancar = async () => {
    await evaluar(`document.getElementById("fd-pausa-vela").click()`);
    await esperarCuadros(60, "arranque");
    await evaluar(`document.getElementById("fd-canvas").focus()`);
    resumen.pasos.arranco = true;
  };

  if (fase === "guardar") {
    await arrancar(); await pausa(2500); await foto("guardar-4-titulo.png");
    // Titulo -> New Game -> episodio -> dificultad (Enter x3, con pausas por la animacion).
    for (const k of ["Enter", "Enter", "Enter", "Enter"]) { await tecla(k, 200); await pausa(700); }
    await pausa(6000); // la persiana de pantalla bloquea el hilo unos segundos
    await esperarCuadros(30, "partida");
    for (let i = 0; i < 4; i++) { await tecla("ArrowUp", 200); }
    await foto("guardar-5-jugando.png");
    // Menu: Esc -> bajar a "Save Game" (3 veces) -> Enter -> espacio 1 -> escribir nombre -> Enter.
    await tecla("Escape", 200); await pausa(500);
    for (let i = 0; i < 3; i++) await tecla("ArrowDown", 200);
    await tecla("Enter", 200); await pausa(400);
    await tecla("Enter", 200); await pausa(400);
    for (const c of "k7") await tecla(c, 150);
    await foto("guardar-6-nombre.png");
    await tecla("Enter", 200); await pausa(1500);
    await foto("guardar-7-guardada.png");
    resumen.pasos.partidas = JSON.parse(await evaluar(`fetch("/api/freedoom/guardadas").then(r => r.text())`));
    resumen.pasos.mensaje = await evaluar(`document.getElementById("msg-fd").textContent`);
    if (!resumen.pasos.partidas.length) throw new Error("no quedo ninguna partida guardada");
  } else if (fase === "recuperar") {
    resumen.pasos.partidas_antes = JSON.parse(await evaluar(`fetch("/api/freedoom/guardadas").then(r => r.text())`));
    await arrancar(); await pausa(2500);
    // Titulo: Enter abre el menu; bajar a "Load Game" (2 veces).
    await tecla("Enter", 200); await pausa(500);
    for (let i = 0; i < 2; i++) await tecla("ArrowDown", 200);
    await tecla("Enter", 200); await pausa(800);
    await foto("recuperar-4-menu-cargar.png");
    await tecla("Enter", 200); await pausa(6000); await esperarCuadros(30, "carga");
    await foto("recuperar-5-cargada.png");
  } else if (fase === "pausa-simulada") {
    // Estado de la red simulado en la pagina: sirve para probar solo la logica de pausa. La prueba
    // con la red real (2 procesos) es la fase "pausa".
    await arrancar(); await pausa(1500);
    resumen.pasos.pausado_antes = await evaluar(`document.getElementById("fd-canvas").dataset.pausado || "no"`);
    await evaluar(`redActualiza = async () => {}; ultimaRed = {estado: "lista", nombre: "prueba"}; fdVigilar()`); await pausa(500);
    resumen.pasos.pausado_al_servir = await evaluar(`document.getElementById("fd-canvas").dataset.pausado || "no"`);
    resumen.pasos.aviso = await evaluar(`document.getElementById("fd-pausa-vela").textContent`);
    const c1 = await cuadros(); await pausa(1500); resumen.pasos.cuadros_en_pausa = (await cuadros()) - c1;
    await foto("pausa-simulada-1-pausado.png");
    await evaluar(`document.getElementById("fd-pausa").click()`); await pausa(500);
    resumen.pasos.no_reanuda_mientras_sirve = await evaluar(`document.getElementById("fd-canvas").dataset.pausado || "no"`);
  } else if (fase === "pausa") {
    // Red real: la pagina ya se unio o creo una red; espera a que /api/red o /api/estado digan "sirviendo".
    await arrancar(); await pausa(1500);
    resumen.pasos.pausado_antes = await evaluar(`document.getElementById("fd-canvas").dataset.pausado || "no"`);
    await foto("pausa-1-jugando.png");
    // Avisa a quien lanzo la prueba (ui_capturas con DEI_K7=1) que ya se esta jugando.
    writeFileSync(join(salida, "jugando.flag"), String(Date.now()));
    const t0 = Date.now();
    for (;;) {
      const p = await evaluar(`document.getElementById("fd-canvas").dataset.pausado || "no"`);
      if (p === "1") { resumen.pasos.pausa_tras_s = Math.round((Date.now() - t0) / 1000); break; }
      if (Date.now() - t0 > 600_000) throw new Error("la pagina no pauso el juego");
      await pausa(1000);
    }
    resumen.pasos.estado_red = await evaluar(`JSON.stringify({red: ultimaRed && ultimaRed.estado, paso: ultimo && ultimo.paso})`);
    resumen.pasos.aviso = await evaluar(`document.getElementById("fd-pausa-vela").textContent`);
    const c1 = await cuadros(); await pausa(1500); resumen.pasos.cuadros_en_pausa = (await cuadros()) - c1;
    await foto("pausa-2-pausado.png");
  }
  resumen.cuadros_al_final = await cuadros();
} catch (x) {
  resumen.error = String(x.stack || x);
  process.exitCode = 1;
} finally {
  writeFileSync(join(salida, `${fase}-resumen.json`), JSON.stringify(resumen, null, 2));
  console.log(JSON.stringify(resumen, null, 2));
  try { hijo.kill(); } catch { /* ya termino */ }
}
