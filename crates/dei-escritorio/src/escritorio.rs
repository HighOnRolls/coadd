// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Ventana propia (Tauri 2) sobre la pagina local de `dei app` (T4.1).
//!
//! Lanza `dei.exe app --sin-navegador --puerto <libre>` como hijo dentro de un Job Object con
//! KILL_ON_JOB_CLOSE (T3.15), muestra la pagina en la ventana y deja un icono en la bandeja.
//! Cerrar la ventana la oculta (el nodo sigue aportando); Salir cierra todo.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::DialogExt;

const SIN_VENTANA: u32 = 0x0800_0000;
const PUERTOS: std::ops::RangeInclusive<u16> = 8150..=8159;
const ESPERA_ARRANQUE: Duration = Duration::from_secs(20);
const ETIQUETA: &str = "main";
const AVISO_BANDEJA: &str =
    "Coadd sigue aportando en segundo plano. Para salir, usá Salir en el ícono junto al reloj.";

#[derive(Debug, Default, PartialEq)]
struct Argumentos {
    carpeta: Option<PathBuf>,
    /// `--sin-navegador` (lo que escribe "Iniciar con Windows"): arrancar directo en la bandeja.
    oculto: bool,
}

/// Acepta los mismos argumentos que el inicio con Windows de `dei app`; `--puerto` se ignora
/// (el puerto se elige libre en 8150-8159).
fn leer_argumentos(mut it: impl Iterator<Item = String>) -> Argumentos {
    let mut a = Argumentos::default();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--carpeta" => a.carpeta = it.next().map(PathBuf::from),
            "--puerto" => {
                it.next();
            }
            "--sin-navegador" => a.oculto = true,
            _ => {}
        }
    }
    a
}

fn carpeta_datos(c: Option<PathBuf>) -> PathBuf {
    c.unwrap_or_else(|| {
        let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
        // N1: igual que `dei_cli::invitacion::carpeta_datos_en` (este crate no depende de dei-cli).
        let nueva = base.join("Coadd");
        let vieja = base.join("DEI");
        if !nueva.exists() && vieja.is_dir() && std::fs::rename(&vieja, &nueva).is_err() {
            return vieja;
        }
        nueva
    })
}

fn puerto_libre() -> Option<u16> {
    PUERTOS
        .clone()
        .find(|p| TcpListener::bind((Ipv4Addr::LOCALHOST, *p)).is_ok())
}

/// Pedido HTTP/1.1 a la pagina local; devuelve el cuerpo si la respuesta fue 200.
/// Lo que cambia algo en la app lleva el token de sesion (S1), que viene dentro de la pagina.
fn pedir(puerto: u16, metodo: &str, ruta: &str) -> Option<String> {
    let extra = if metodo == "GET" {
        String::new()
    } else {
        let pagina = pedir_con(puerto, "GET", "/", "")?;
        let ini = pagina.find("window.__TOKEN = \"")? + "window.__TOKEN = \"".len();
        let fin = ini + pagina.get(ini..)?.find('"')?;
        format!("X-Coadd-Token: {}\r\n", pagina.get(ini..fin)?)
    };
    pedir_con(puerto, metodo, ruta, &extra)
}

fn pedir_con(puerto: u16, metodo: &str, ruta: &str, extra: &str) -> Option<String> {
    let dir = SocketAddr::from((Ipv4Addr::LOCALHOST, puerto));
    let mut s = TcpStream::connect_timeout(&dir, Duration::from_secs(1)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(3))).ok()?;
    write!(
        s,
        "{metodo} {ruta} HTTP/1.1\r\nHost: 127.0.0.1:{puerto}\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut t = String::new();
    s.read_to_string(&mut t).ok()?;
    let (cabecera, cuerpo) = t.split_once("\r\n\r\n")?;
    cabecera
        .starts_with("HTTP/1.1 200")
        .then(|| cuerpo.to_string())
}

fn aportando(cuerpo: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(cuerpo)
        .ok()
        .and_then(|v| v["conectado"].as_bool())
        .unwrap_or(false)
}

fn bloqueo<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `dei.exe` que viaja al lado de este ejecutable.
fn exe_dei() -> Result<PathBuf, String> {
    let propio = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = propio.parent().ok_or("sin carpeta del ejecutable")?;
    let dei = dir.join("dei.exe");
    if dei.is_file() {
        Ok(dei)
    } else {
        Err(format!(
            "no encuentro {} junto a dei-escritorio.exe",
            dei.display()
        ))
    }
}

fn lanzar_hijo(carpeta: &Path, puerto: u16, log: &Path) -> Result<Child, String> {
    let dei = exe_dei()?;
    let propio = std::env::current_exe().map_err(|e| e.to_string())?;
    let salida = File::create(log).map_err(|e| format!("no pude crear {}: {e}", log.display()))?;
    let errores = salida.try_clone().map_err(|e| e.to_string())?;
    Command::new(dei)
        .args([
            "app",
            "--sin-navegador",
            "--puerto",
            &puerto.to_string(),
            "--carpeta",
        ])
        .arg(carpeta)
        // "Iniciar con Windows" de la pagina debe apuntar a este ejecutable (T4.1).
        .env("DEI_EXE_INICIO", propio)
        .stdin(Stdio::null())
        .stdout(salida)
        .stderr(errores)
        .creation_flags(SIN_VENTANA)
        .spawn()
        .map_err(|e| format!("no pude lanzar dei.exe: {e}"))
}

fn cola_log(log: &Path) -> String {
    let t = std::fs::read_to_string(log).unwrap_or_default();
    let lineas: Vec<&str> = t.lines().collect();
    lineas[lineas.len().saturating_sub(15)..].join("\n")
}

/// Una sola instancia por carpeta de datos: dos nodos en el mismo equipo se pisarian.
/// El candado es un archivo abierto sin compartir; Windows lo suelta solo al morir el proceso.
fn candado(carpeta: &Path) -> Option<File> {
    OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .share_mode(0)
        .open(carpeta.join("dei-escritorio.lock"))
        .ok()
}

fn mostrar(app: &AppHandle) {
    if let Some(v) = app.get_webview_window(ETIQUETA) {
        let _ = v.show();
        let _ = v.unminimize();
        let _ = v.set_focus();
    }
}

fn mostrar_error(v: &WebviewWindow, texto: &str) {
    let html = format!(
        "document.body.innerHTML='<pre style=\"white-space:pre-wrap;padding:1em\">'+{}+'</pre>'",
        serde_json::Value::String(texto.into())
    );
    let _ = v.eval(&html);
}

/// Pide `/api/salir` y, si el hijo no termina en 3 s, lo mata; despues cierra la aplicacion.
fn salir(app: AppHandle, hijo: Arc<Mutex<Child>>, puerto: u16) {
    std::thread::spawn(move || {
        let _ = pedir(puerto, "POST", "/api/salir");
        let limite = Instant::now() + Duration::from_secs(3);
        while Instant::now() < limite && !matches!(bloqueo(&hijo).try_wait(), Ok(Some(_))) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = bloqueo(&hijo).kill();
        app.exit(0);
    });
}

pub fn principal() {
    let args = leer_argumentos(std::env::args().skip(1));
    let carpeta = carpeta_datos(args.carpeta);
    let _ = std::fs::create_dir_all(&carpeta);
    let log = carpeta.join("dei-escritorio.log");

    let r = tauri::Builder::default()
        // M1: un segundo lanzamiento no crea otro nodo: trae al frente la ventana de la primera
        // instancia (aunque estuviera en la bandeja). El plugin sale antes de `setup`.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            mostrar(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            // Una sola instancia por carpeta de datos (la del plugin cubre el caso normal: mismo ejecutable).
            let Some(archivo_candado) = candado(&carpeta) else {
                app.handle().exit(0);
                return Ok(());
            };
            app.manage(archivo_candado);
            // T3.15: si dei-escritorio muere a la fuerza, Windows mata al nodo hijo.
            dei_ggml::tope_ram::matar_hijos_al_morir();

            let (puerto, hijo) = match puerto_libre()
                .ok_or_else(|| "no hay un puerto libre entre 8150 y 8159".to_string())
                .and_then(|p| lanzar_hijo(&carpeta, p, &log).map(|h| (p, h)))
            {
                Ok((p, h)) => (p, Some(h)),
                Err(m) => {
                    let _ = std::fs::write(&log, &m);
                    (0, None)
                }
            };
            let hijo = hijo.map(|h| Arc::new(Mutex::new(h)));
            let v = WebviewWindowBuilder::new(app, ETIQUETA, WebviewUrl::App("index.html".into()))
                .title("Coadd")
                .inner_size(1000.0, 760.0)
                .visible(!args.oculto)
                .build()?;

            // Cerrar = a la bandeja; la primera vez, un aviso.
            let aviso_visto = carpeta.join("aviso-bandeja");
            let app2 = app.handle().clone();
            let v2 = v.clone();
            v.on_window_event(move |ev| {
                if let WindowEvent::CloseRequested { api, .. } = ev {
                    api.prevent_close();
                    let _ = v2.hide();
                    if !aviso_visto.exists() {
                        let _ = std::fs::write(&aviso_visto, "1");
                        app2.dialog()
                            .message(AVISO_BANDEJA)
                            .title("Coadd")
                            .show(|_| {});
                    }
                }
            });

            let abrir = MenuItem::with_id(app, "abrir", "Abrir", true, None::<&str>)?;
            let estado = MenuItem::with_id(app, "estado", "Aportando: no", false, None::<&str>)?;
            let salir_item = MenuItem::with_id(app, "salir", "Salir", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&abrir, &estado, &salir_item])?;
            let hijo_menu = hijo.clone();
            let mut bandeja = TrayIconBuilder::new()
                .tooltip("Coadd")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, ev| match ev.id().as_ref() {
                    "abrir" => mostrar(app),
                    "salir" => match &hijo_menu {
                        Some(h) => salir(app.clone(), h.clone(), puerto),
                        None => app.exit(0),
                    },
                    _ => {}
                })
                .on_tray_icon_event(|t, ev| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = ev
                    {
                        mostrar(t.app_handle());
                    }
                });
            if let Some(i) = app.default_window_icon() {
                bandeja = bandeja.icon(i.clone());
            }
            let _bandeja = bandeja.build(app)?;

            let Some(hijo) = hijo else {
                mostrar_error(
                    &v,
                    &format!("Coadd no pudo arrancar.\n\n{}", cola_log(&log)),
                );
                return Ok(());
            };
            // Espera a que la pagina responda; despues vigila al hijo y el texto de la bandeja.
            let app3 = app.handle().clone();
            std::thread::spawn(move || {
                let limite = Instant::now() + ESPERA_ARRANQUE;
                let mut listo = false;
                while Instant::now() < limite {
                    if matches!(bloqueo(&hijo).try_wait(), Ok(Some(_))) {
                        break;
                    }
                    if pedir(puerto, "GET", "/api/estado").is_some() {
                        listo = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                if listo {
                    if let Ok(u) = format!("http://127.0.0.1:{puerto}/").parse() {
                        let _ = v.navigate(u);
                    }
                } else {
                    let _ = bloqueo(&hijo).kill();
                    mostrar_error(
                        &v,
                        &format!(
                            "Coadd no arrancó en 20 s.\n\nLog ({}):\n{}",
                            log.display(),
                            cola_log(&log)
                        ),
                    );
                    let _ = v.show();
                    return;
                }
                let mut texto = false;
                loop {
                    // El hijo terminó (por ejemplo, botón Salir de la página): cerrar todo.
                    if matches!(bloqueo(&hijo).try_wait(), Ok(Some(_))) {
                        app3.exit(0);
                        return;
                    }
                    let ahora = pedir(puerto, "GET", "/api/estado").is_some_and(|c| aportando(&c));
                    if ahora != texto {
                        texto = ahora;
                        let _ = estado.set_text(if ahora {
                            "Aportando: sí"
                        } else {
                            "Aportando: no"
                        });
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!());
    if let Err(e) = r {
        let _ = std::fs::write(
            carpeta_datos(None).join("dei-escritorio-error.txt"),
            e.to_string(),
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Argumentos {
        leer_argumentos(v.iter().map(|s| s.to_string()))
    }

    /// S1: el POST a la app lleva el token que viene dentro de la pagina; el GET no hace falta.
    #[test]
    fn el_post_lleva_el_token_de_la_pagina() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let puerto = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let mut vistos = Vec::new();
            for _ in 0..2 {
                let (mut s, _) = l.accept().unwrap();
                // El pedido llega en varios trozos: se lee hasta el final de la cabecera.
                let mut pedido = String::new();
                while !pedido.contains("\r\n\r\n") {
                    let mut b = [0u8; 512];
                    let n = s.read(&mut b).unwrap();
                    pedido.push_str(&String::from_utf8_lossy(&b[..n]));
                }
                let cuerpo = if pedido.starts_with("GET /") {
                    "<script>window.__TOKEN = \"abc123\";</script>"
                } else {
                    "ok"
                };
                write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{cuerpo}",
                    cuerpo.len()
                )
                .unwrap();
                vistos.push(pedido);
            }
            vistos
        });
        assert_eq!(pedir(puerto, "POST", "/api/salir").as_deref(), Some("ok"));
        let vistos = h.join().unwrap();
        assert!(vistos[1].starts_with("POST /api/salir"));
        assert!(
            vistos[1].contains("X-Coadd-Token: abc123\r\n"),
            "{}",
            vistos[1]
        );
    }

    #[test]
    fn argumentos_del_inicio_con_windows() {
        let a = args(&[
            "--carpeta",
            r"C:\x y",
            "--puerto",
            "8140",
            "--sin-navegador",
        ]);
        assert_eq!(a.carpeta, Some(PathBuf::from(r"C:\x y")));
        assert!(a.oculto);
        assert_eq!(args(&[]), Argumentos::default());
    }

    #[test]
    fn estado_aportando() {
        assert!(aportando(r#"{"conectado":true}"#));
        assert!(!aportando(r#"{"conectado":false}"#));
        assert!(!aportando("no es json"));
    }

    #[test]
    fn candado_unico() {
        let d = std::env::temp_dir().join(format!("dei-esc-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = candado(&d);
        assert!(a.is_some());
        assert!(candado(&d).is_none());
        drop(a);
        assert!(candado(&d).is_some());
        let _ = std::fs::remove_dir_all(&d);
    }
}
