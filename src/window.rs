//! Posicao segura da janela dentro da area util do monitor (Windows).

use eframe::egui;

/// Mantem a janela inteira dentro da area util do monitor, com uma margem.
pub fn clamp_position(
    pos: egui::Pos2,
    size: egui::Vec2,
    monitor: egui::Vec2,
    native_pixels_per_point: Option<f32>,
) -> [f32; 2] {
    let margin = 8.0;
    let fallback = egui::Rect::from_min_size(egui::Pos2::ZERO, monitor);
    let work = monitor_areas(pos + size / 2.0, native_pixels_per_point.unwrap_or(1.0).max(0.1))
        .map_or(fallback, |areas| areas.work);
    let min_x = work.left() + margin;
    let min_y = work.top() + margin;
    let max_x = (work.right() - size.x - margin).max(min_x);
    let max_y = (work.bottom() - size.y - margin).max(min_y);
    [pos.x.clamp(min_x, max_x), pos.y.clamp(min_y, max_y)]
}

/// Retangulos de um monitor em pontos logicos: tela inteira e area util (sem a barra de tarefas).
pub struct MonitorAreas {
    pub full: egui::Rect,
    pub work: egui::Rect,
}

/// Faixa que a barra de tarefas ocupa no monitor onde esta `point`, se for horizontal e visivel.
pub fn taskbar_strip(point: egui::Pos2, pixels_per_point: f32) -> Option<egui::Rect> {
    let MonitorAreas { full, work } = monitor_areas(point, pixels_per_point)?;
    if work.bottom() < full.bottom() {
        Some(egui::Rect::from_min_max(egui::pos2(full.left(), work.bottom()), full.max))
    } else if work.top() > full.top() {
        Some(egui::Rect::from_min_max(full.min, egui::pos2(full.right(), work.top())))
    } else {
        None
    }
}

#[cfg(target_os = "windows")]
fn monitor_areas(point: egui::Pos2, pixels_per_point: f32) -> Option<MonitorAreas> {
    use std::ffi::c_void;

    #[repr(C)]
    struct WinPoint { x: i32, y: i32 }
    #[repr(C)]
    struct WinRect { left: i32, top: i32, right: i32, bottom: i32 }
    #[repr(C)]
    struct MonitorInfo { cb_size: u32, monitor: WinRect, work: WinRect, flags: u32 }

    unsafe extern "system" {
        fn MonitorFromPoint(point: WinPoint, flags: u32) -> *mut c_void;
        fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    }

    let to_rect = |r: &WinRect| {
        egui::Rect::from_min_max(
            egui::pos2(r.left as f32 / pixels_per_point, r.top as f32 / pixels_per_point),
            egui::pos2(r.right as f32 / pixels_per_point, r.bottom as f32 / pixels_per_point),
        )
    };
    let point = WinPoint {
        x: (point.x * pixels_per_point).round() as i32,
        y: (point.y * pixels_per_point).round() as i32,
    };
    unsafe {
        let monitor = MonitorFromPoint(point, 2);
        if monitor.is_null() {
            return None;
        }
        let mut info: MonitorInfo = std::mem::zeroed();
        info.cb_size = std::mem::size_of::<MonitorInfo>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        Some(MonitorAreas { full: to_rect(&info.monitor), work: to_rect(&info.work) })
    }
}

#[cfg(not(target_os = "windows"))]
fn monitor_areas(_point: egui::Pos2, _pixels_per_point: f32) -> Option<MonitorAreas> {
    None
}

/// Acha a janela pelo titulo exato.
#[cfg(target_os = "windows")]
fn find_window(title: &str) -> Option<*mut std::ffi::c_void> {
    unsafe extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> *mut std::ffi::c_void;
    }
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
    (!hwnd.is_null()).then_some(hwnd)
}

/// Traz a janela para a frente das outras janelas "sempre no topo", sem tirar o foco de ninguem.
/// A barra de tarefas sobe ao ser clicada e cobriria a faixa; isso a devolve para cima.
#[cfg(target_os = "windows")]
pub fn bring_to_top(title: &str) {
    const HWND_TOPMOST: isize = -1;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;

    unsafe extern "system" {
        fn SetWindowPos(hwnd: *mut std::ffi::c_void, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    }
    if let Some(hwnd) = find_window(title) {
        unsafe {
            SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn bring_to_top(_title: &str) {}

/// Tira sombra, borda e cantos arredondados que o Windows 11 poe em janelas sem moldura,
/// para o painel flutuante mostrar so os medidores.
#[cfg(target_os = "windows")]
pub fn remove_native_frame(title: &str) -> bool {
    use std::ffi::c_void;

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_DONOTROUND: u32 = 1;
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: *mut c_void, attribute: u32, value: *const c_void, size: u32) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: *mut c_void, margins: *const [i32; 4]) -> i32;
    }

    let Some(hwnd) = find_window(title) else {
        return false;
    };
    unsafe {
        let size = std::mem::size_of::<u32>() as u32;
        let no_round = DWMWCP_DONOTROUND;
        let no_border = DWMWA_COLOR_NONE;
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &no_round as *const _ as *const c_void, size);
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &no_border as *const _ as *const c_void, size);
        // Sem margem de moldura estendida: some a linha de 1 px no topo da janela.
        let no_margins = [0i32; 4];
        DwmExtendFrameIntoClientArea(hwnd, &no_margins);
        make_borderless_popup(hwnd);
    }
    true
}

#[cfg(not(target_os = "windows"))]
pub fn remove_native_frame(_title: &str) -> bool {
    true
}

/// Tamanho do icone da bandeja no sistema (16 a 100% de escala, mais em telas maiores).
#[cfg(target_os = "windows")]
pub fn tray_icon_size() -> u32 {
    const SM_CXSMICON: i32 = 49;
    unsafe extern "system" {
        fn GetSystemMetrics(index: i32) -> i32;
    }
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) };
    if size > 0 { size as u32 } else { 16 }
}

#[cfg(not(target_os = "windows"))]
pub fn tray_icon_size() -> u32 {
    32
}

#[cfg(target_os = "windows")]
thread_local! {
    /// Janelas ja recortadas e o recorte usado, para so refazer quando mudar.
    static CLIPPED: std::cell::RefCell<std::collections::HashMap<usize, (i32, i32, i32, i32, i32, bool)>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// O Windows deixa uma linha cinza de 1 px no topo de janelas sem moldura. Recorta a janela
/// para fora das `rows` primeiras linhas (fisicas), o que inclui essa, e, se houver `width`,
/// para fora do que passar dessa largura (fisica).
#[cfg(target_os = "windows")]
fn clip_edges(hwnd: *mut std::ffi::c_void, top: i32, bottom: i32, width: Option<i32>, hidden: bool) {
    use std::ffi::c_void;

    #[repr(C)]
    struct WinRect { left: i32, top: i32, right: i32, bottom: i32 }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut c_void;
    }
    unsafe extern "system" {
        fn GetWindowRect(hwnd: *mut c_void, rect: *mut WinRect) -> i32;
        fn SetWindowRgn(hwnd: *mut c_void, region: *mut c_void, redraw: i32) -> i32;
    }

    let mut rect = WinRect { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return;
    }
    let size = (rect.right - rect.left, rect.bottom - rect.top);
    let visible_width = width.map_or(size.0, |w| w.clamp(1, size.0));
    let key = (size.0, size.1, top, bottom, visible_width, hidden);
    let already_clipped = CLIPPED.with(|map| map.borrow().get(&(hwnd as usize)) == Some(&key));
    if already_clipped {
        return;
    }
    unsafe {
        // Depois do SetWindowRgn o sistema e dono da regiao.
        let region = if hidden {
            // Regiao vazia: a janela some e deixa de receber o mouse, sem esconder a janela de verdade.
            CreateRectRgn(0, 0, 0, 0)
        } else {
            CreateRectRgn(0, top, visible_width, (size.1 - bottom).max(top + 1))
        };
        // Sem pedir redesenho: o redesenho forcado pinta o fundo de classe antigo do Windows.
        SetWindowRgn(hwnd, region, 0);
    }
    CLIPPED.with(|map| map.borrow_mut().insert(hwnd as usize, key));
}

/// Recorta da janela as `top` primeiras e as `bottom` ultimas linhas (pixels fisicos) e, se houver
/// `width`, o que passa dessa largura: o recorte deixa de aparecer e de receber o mouse. Sempre
/// corta a linha cinza do topo.
#[cfg(target_os = "windows")]
pub fn clip_window(title: &str, top: i32, bottom: i32, width: Option<i32>) {
    if let Some(hwnd) = find_window(title) {
        clip_edges(hwnd, top.max(1), bottom.max(0), width, is_hidden(title));
    }
}

#[cfg(not(target_os = "windows"))]
pub fn clip_window(_title: &str, _top: i32, _bottom: i32, _width: Option<i32>) {}

/// Deixa a janela como popup puro: sem legenda, borda, menu nem botoes. Com esses estilos o
/// Windows redesenha uma moldura no tema antigo quando a regiao ou o foco mudam (no hover);
/// sem eles nao existe area de moldura para desenhar, e tambem nao ha sombra.
#[cfg(target_os = "windows")]
fn make_borderless_popup(hwnd: *mut std::ffi::c_void) {
    use std::ffi::c_void;

    const GWL_STYLE: i32 = -16;
    const GCLP_HBRBACKGROUND: i32 = -10;
    const NULL_BRUSH: i32 = 5;
    const WS_POPUP: isize = 0x8000_0000u32 as i32 as isize;
    const FRAME_STYLES: isize = 0x00C0_0000 // legenda e borda
        | 0x0004_0000 // moldura de redimensionar
        | 0x0008_0000 // menu do sistema
        | 0x0002_0000 // minimizar
        | 0x0001_0000; // maximizar
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOZORDER: u32 = 0x0004;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_FRAMECHANGED: u32 = 0x0020;

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn GetStockObject(kind: i32) -> *mut c_void;
    }
    unsafe extern "system" {
        fn SetClassLongPtrW(hwnd: *mut c_void, index: i32, value: isize) -> usize;
    }
    unsafe extern "system" {
        fn GetWindowLongPtrW(hwnd: *mut c_void, index: i32) -> isize;
        fn SetWindowLongPtrW(hwnd: *mut c_void, index: i32, value: isize) -> isize;
        fn SetWindowPos(hwnd: *mut c_void, after: isize, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    }

    unsafe {
        // Sem pincel de fundo: o Windows nao pinta a janela com a cor classica antes do egui.
        SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, GetStockObject(NULL_BRUSH) as isize);
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let wanted = (style & !FRAME_STYLES) | WS_POPUP;
        if wanted == style {
            return;
        }
        SetWindowLongPtrW(hwnd, GWL_STYLE, wanted);
        SetWindowPos(
            hwnd,
            0,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

#[cfg(target_os = "windows")]
thread_local! {
    /// Titulos das janelas "escondidas" por regiao vazia.
    static HIDDEN: std::cell::RefCell<std::collections::HashSet<String>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
}

#[cfg(target_os = "windows")]
fn is_hidden(title: &str) -> bool {
    HIDDEN.with(|set| set.borrow().contains(title))
}

/// Esconde ou mostra a janela sem usar `Visible`. Esconder de verdade faz o Windows refazer os
/// estilos da janela ao mostrar de novo (a moldura antiga aparece por alguns quadros) e faz o
/// egui parar de rodar a interface, o que derruba a faixa da barra de tarefas. Com a regiao
/// vazia a janela continua existindo, so nao aparece nem recebe o mouse.
#[cfg(target_os = "windows")]
pub fn set_hidden(title: &str, hidden: bool) {
    HIDDEN.with(|set| {
        let mut set = set.borrow_mut();
        if hidden {
            set.insert(title.to_owned());
        } else {
            set.remove(title);
        }
    });
}

#[cfg(not(target_os = "windows"))]
pub fn set_hidden(_title: &str, _hidden: bool) {}
