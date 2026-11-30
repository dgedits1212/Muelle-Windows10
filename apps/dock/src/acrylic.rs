//! Glass for Windows 10.
//!
//! Windows 11 gives the dock a host backdrop brush (`DWMWA_USE_HOSTBACKDROPBRUSH`);
//! Windows 10 does not, and the brush stays black. Windows 10 (1803 and later)
//! does have the DWM's own acrylic, which blurs whatever is behind a window.
//! It is only reachable through the undocumented `SetWindowCompositionAttribute`
//! (the same call Windows' own Start menu and taskbar tweaks use), and it blurs
//! a whole window, not a visual.
//!
//! So the dock gets one extra window, **glass**, directly under the visual
//! window and as large as it. The window region cuts it to the dock's rounded
//! plate, every frame, following magnification, drag and auto-hide. The visual
//! window draws the tint, the lens coating, the sheen and the rim on top, exactly
//! as it does over the Windows 11 backdrop. The glass window never takes input:
//! its region is the plate, which the input window already covers and sits above.
//!
//! Everything fails soft: without the call, or with transparency off, the dock
//! is drawn solid, as it was before.
//!
//! The material has two modes. **Blur** (the default) is the DWM's classic
//! blur-behind, which follows the window region, so the blur takes the plate's
//! shape. **Acrylic** is prettier but Windows 10 ignores the window region
//! with it, so the blur fills the whole rectangle of the window.
//!
//! The mode is read once, from the `MUELLE_W10_GLASS` environment variable or,
//! failing that, from `%LOCALAPPDATA%\Muelle\glass.txt`: `blur`, `acrylic`
//! or `off`.

use std::{cell::Cell, ffi::c_void, path::Path, sync::OnceLock};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn},
        System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SWP_HIDEWINDOW,
            SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, WM_NCHITTEST, WNDCLASSW,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        },
    },
    core::{s, w},
};

use crate::appearance::Material;

/// `WCA_ACCENT_POLICY`.
const ACCENT_POLICY: u32 = 19;
const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

#[repr(C)]
struct AccentPolicy {
    state: u32,
    flags: u32,
    /// Alpha, blue, green and red from the top byte down.
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct CompositionAttribute {
    attribute: u32,
    data: *mut c_void,
    size: usize,
}

type SetWindowCompositionAttribute =
    unsafe extern "system" fn(HWND, *mut CompositionAttribute) -> i32;

/// What the user asked for through `MUELLE_W10_GLASS`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Choice {
    Acrylic,
    Blur,
    Off,
}

fn choice() -> Choice {
    static CHOICE: OnceLock<Choice> = OnceLock::new();
    *CHOICE.get_or_init(|| {
        let text = std::env::var("MUELLE_W10_GLASS")
            .ok()
            .or_else(|| {
                let folder = std::env::var_os("LOCALAPPDATA")?;
                std::fs::read_to_string(Path::new(&folder).join("Muelle").join("glass.txt")).ok()
            })
            .unwrap_or_default();
        match text.trim().to_ascii_lowercase().as_str() {
            "off" | "0" | "false" | "no" => Choice::Off,
            "acrylic" | "acrilico" | "acrílico" => Choice::Acrylic,
            _ => Choice::Blur,
        }
    })
}

/// Whether the dock should be glass right now: Windows 10 with the acrylic
/// build, transparency on in Settings and energy saver off.
#[must_use]
pub fn wanted() -> bool {
    choice() != Choice::Off && muelle_shell::system::acrylic_enabled()
}

/// One line in the log that says why the dock is, or is not, glass: this is
/// the first thing to read when Windows 10 draws it solid.
pub fn report(window: bool) {
    muelle_shell::log::line(&format!(
        "vidrio de Windows 10: compatible={} transparencia_y_ahorro_ok={} modo={} ventana={window}",
        muelle_shell::system::acrylic_supported(),
        muelle_shell::system::acrylic_enabled(),
        match choice() {
            Choice::Acrylic => "acrilico",
            Choice::Blur => "desenfoque",
            Choice::Off => "apagado",
        },
    ));
}

/// The window that blurs what is behind the dock.
pub struct Glass {
    hwnd: HWND,
    /// The last accent applied, so a steady look costs nothing.
    accent: Cell<Option<(u32, u32)>>,
    /// The last region applied, in window coordinates.
    region: Cell<Option<[i32; 5]>>,
}

impl Glass {
    /// Creates the (hidden) window, or `None` where Windows 11 or an older
    /// Windows 10 makes it pointless, or the window or the call is missing.
    #[must_use]
    pub fn create() -> Option<Self> {
        if choice() == Choice::Off || !muelle_shell::system::acrylic_supported() {
            report(false);
            return None;
        }
        // SAFETY: Registers a class and creates a window of this process; the
        // exported function is looked up by name and only called through its
        // documented-by-use signature.
        unsafe {
            GetProcAddress(
                GetModuleHandleW(w!("user32.dll")).ok()?,
                s!("SetWindowCompositionAttribute"),
            )?;
            let instance = GetModuleHandleW(None).ok()?;
            let class = w!("MuelleGlass");
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(glass_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                w!("Muelle glass"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .map_err(|error| {
                muelle_shell::log::line(&format!(
                    "vidrio de Windows 10: crear la ventana: {error}"
                ));
            })
            .ok()?;
            report(true);
            Some(Self {
                hwnd,
                accent: Cell::new(None),
                region: Cell::new(None),
            })
        }
    }

    /// Sets how strongly the blur is tinted for this material, in the
    /// colour of the dock's own tint.
    pub fn style(&self, light: bool, material: Material) {
        // The dock draws its tint over this one: the blur's own is only
        // enough to keep it from looking washed out.
        let alpha: u32 = match material {
            Material::Clear => 0x01,
            Material::LiquidGlass => 0x0A,
            Material::Standard => 0x28,
            Material::Frosted => 0x60,
        };
        let (red, green, blue): (u32, u32, u32) = if light {
            (0xF2, 0xF6, 0xFC)
        } else {
            (0x14, 0x1A, 0x24)
        };
        let color = (alpha << 24) | (blue << 16) | (green << 8) | red;
        let state = if choice() == Choice::Blur {
            ACCENT_ENABLE_BLURBEHIND
        } else {
            ACCENT_ENABLE_ACRYLICBLURBEHIND
        };
        if self.accent.get() == Some((state, color)) {
            return;
        }
        let applied = set_accent(self.hwnd, state, color);
        muelle_shell::log::line(&format!(
            "vidrio de Windows 10: acento {state} con color {color:08X}: {}",
            if applied { "aplicado" } else { "fallo" }
        ));
        if applied {
            self.accent.set(Some((state, color)));
        }
    }

    /// Puts the window over the visual window's area and just under it.
    /// `above` is the visual window, already placed.
    pub fn place(&self, above: HWND, zone: &RECT, visible: bool) {
        let show = if visible {
            SWP_SHOWWINDOW
        } else {
            SWP_HIDEWINDOW
        };
        // SAFETY: Both windows are ours and alive; this only moves them.
        unsafe {
            if let Err(error) = SetWindowPos(
                self.hwnd,
                Some(above),
                zone.left,
                zone.top,
                zone.right - zone.left,
                zone.bottom - zone.top,
                SWP_NOACTIVATE | show,
            ) {
                muelle_shell::log::line(&format!(
                    "vidrio de Windows 10: colocar la ventana: {error}"
                ));
            }
        }
        self.region.set(None);
    }

    /// Cuts the glass to the dock's plate. `plate` is `[x, y, width, height]`
    /// in window coordinates, and `radius` its corner radius. It is drawn one
    /// pixel inside, so a frame of difference between the blur and the
    /// compositor hides under the rim.
    pub fn shape(&self, plate: [f32; 4], radius: f32) {
        let [x, y, width, height] = plate;
        let left = x.round() as i32 + 1;
        let top = y.round() as i32 + 1;
        let right = (x + width).round() as i32 - 1;
        let bottom = (y + height).round() as i32 - 1;
        if right <= left || bottom <= top {
            return;
        }
        let corner = (2.0 * radius).round() as i32;
        let key = [left, top, right, bottom, corner];
        if self.region.get() == Some(key) {
            return;
        }
        self.region.set(Some(key));
        // SAFETY: A new region the window owns from now on.
        unsafe {
            let region = CreateRoundRectRgn(left, top, right + 1, bottom + 1, corner, corner);
            let _ = SetWindowRgn(self.hwnd, Some(region), true);
        }
    }
}

impl Drop for Glass {
    fn drop(&mut self) {
        // SAFETY: Our own window, on the thread that made it.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn set_accent(hwnd: HWND, state: u32, gradient_color: u32) -> bool {
    // SAFETY: The function takes a window and a pointer to an attribute
    // description, which is alive for the call; the signature is the one every
    // user of this export relies on.
    unsafe {
        let Ok(user32) = GetModuleHandleW(w!("user32.dll")) else {
            return false;
        };
        let Some(function) = GetProcAddress(user32, s!("SetWindowCompositionAttribute")) else {
            return false;
        };
        let set = std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            SetWindowCompositionAttribute,
        >(function);
        let mut policy = AccentPolicy {
            state,
            flags: 2,
            gradient_color,
            animation_id: 0,
        };
        let mut data = CompositionAttribute {
            attribute: ACCENT_POLICY,
            data: (&raw mut policy).cast(),
            size: size_of::<AccentPolicy>(),
        };
        set(hwnd, &raw mut data) != 0
    }
}

/// The window is only a backdrop: it is transparent to the mouse.
unsafe extern "system" fn glass_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    const HTTRANSPARENT: isize = -1;
    if msg == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT);
    }
    // SAFETY: Forwards the message this window received, untouched.
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}
