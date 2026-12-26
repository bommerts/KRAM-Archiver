use crate::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GpPointF {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GpStartupInput {
    pub(crate) GdiplusVersion: u32,
    pub(crate) DebugEventCallback: *mut c_void,
    pub(crate) SuppressBackgroundThread: i32,
    pub(crate) SuppressExternalCodecs: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct GdiPlus {
    pub(crate) dll: *mut HINSTANCE__,
    pub(crate) token: usize,
    pub(crate) ready: bool,
    pub(crate) Startup:
        Option<unsafe extern "C" fn(*mut usize, *mut GpStartupInput, *mut c_void) -> i32>,
    pub(crate) Shutdown: Option<unsafe extern "C" fn(usize)>,
    pub(crate) CreateFromHDC: Option<unsafe extern "C" fn(*mut HDC__, *mut *mut c_void) -> i32>,
    pub(crate) DeleteGraphics: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) SetSmoothingMode: Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    pub(crate) SetPixelOffsetMode: Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    pub(crate) GraphicsClear: Option<unsafe extern "C" fn(*mut c_void, u32) -> i32>,
    pub(crate) CreateSolidFill: Option<unsafe extern "C" fn(u32, *mut *mut c_void) -> i32>,
    pub(crate) CreateLineBrush: Option<
        unsafe extern "C" fn(*mut GpPointF, *mut GpPointF, u32, u32, i32, *mut *mut c_void) -> i32,
    >,
    pub(crate) FreeBrush: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) CreatePen1: Option<unsafe extern "C" fn(u32, f32, i32, *mut *mut c_void) -> i32>,
    pub(crate) SetPenStartCap: Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    pub(crate) SetPenEndCap: Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    pub(crate) SetPenLineJoin: Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    pub(crate) FreePen: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) CreatePath: Option<unsafe extern "C" fn(i32, *mut *mut c_void) -> i32>,
    pub(crate) DeletePath: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) StartPathFigure: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) ClosePathFigure: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    pub(crate) AddPathLine: Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32) -> i32>,
    pub(crate) AddPathLine2: Option<unsafe extern "C" fn(*mut c_void, *mut GpPointF, i32) -> i32>,
    pub(crate) AddPathArc:
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32) -> i32>,
    pub(crate) AddPathBezier:
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32) -> i32>,
    pub(crate) AddPathEllipse: Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32) -> i32>,
    pub(crate) AddPathRectangle:
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32) -> i32>,
    pub(crate) DrawPath: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32>,
    pub(crate) FillPath: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32>,
    pub(crate) DrawLine:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f32, f32, f32, f32) -> i32>,
    pub(crate) DrawLines:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut GpPointF, i32) -> i32>,
    pub(crate) DrawArc:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f32, f32, f32, f32, f32, f32) -> i32>,
    pub(crate) DrawEllipse:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f32, f32, f32, f32) -> i32>,
    pub(crate) FillEllipse:
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f32, f32, f32, f32) -> i32>,
    pub(crate) CreateBitmapFromScan0:
        Option<unsafe extern "C" fn(i32, i32, i32, i32, *mut u8, *mut *mut c_void) -> i32>,
    pub(crate) GetImageGraphicsContext:
        Option<unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32>,
    pub(crate) DisposeImage: Option<unsafe extern "C" fn(*mut c_void) -> i32>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IconCacheEntry {
    pub(crate) icon_id: i32,
    pub(crate) sz: i32,
    pub(crate) col: u32,
    pub(crate) is_dark: bool,
    pub(crate) hbmp: *mut HBITMAP__,
    pub(crate) bw: i32,
    pub(crate) bh: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct IconCtx {
    pub(crate) g: *mut c_void,
    pub(crate) ox: f32,
    pub(crate) oy: f32,
    pub(crate) sc: f32,
}
// Antialiased icons and drawing primitives backed by GDI+.
// - Dynamically loads Windows built-in gdiplus.dll (Flat API)
// - Normalized 24x24 design grid with cubic Beziers, arcs, linear gradients,
// duotone tinted fills, and rounded caps/joins
// - Zero-churn premultiplied 32bpp ARGB bitmap cache blitted via AlphaBlend
// - Native DPI-aware app icon loading (LoadIconWithScaleDown + LoadImageW)
pub(crate) static mut g_hicon_big: *mut HICON__ = ptr::null_mut::<HICON__>();
pub(crate) static mut g_hicon_small: *mut HICON__ = ptr::null_mut::<HICON__>();
pub(crate) static mut g_hicon_about: *mut HICON__ = ptr::null_mut::<HICON__>();
const GP_OK: i32 = 0;
const GP_UNIT_PIXEL: i32 = 2;
const GP_FILL_ALTERNATE: i32 = 0;
const GP_FILL_WINDING: i32 = 1;
const GP_LINECAP_FLAT: i32 = 0;
const GP_LINECAP_ROUND: i32 = 2;
const GP_LINEJOIN_ROUND: i32 = 2;
const GP_SMOOTH_ANTIALIAS: i32 = 4;
const GP_PIXELOFFSET_HQ: i32 = 2;
const GP_WRAP_TILEFLIPXY: i32 = 3;
const GP_PIXFMT_32BPP_PARGB: i32 = 925707;

static mut gp: GdiPlus = unsafe { core::mem::zeroed() };
static mut s_cache: [IconCacheEntry; 192] = [unsafe { core::mem::zeroed() }; 192];
static mut s_cache_count: i32 = 0;

// Finished rounded boxes and ratio bars, because copying one is many times faster than
// drawing it with GDI+. Those used longest ago go when there are too many.
#[derive(Clone, Copy)]
struct KeptPicture {
    key: [u32; 6],
    hbmp: *mut HBITMAP__,
    bytes: usize,
    used: u32,
}
const KEPT_BYTES: usize = 2 << 20;
static mut s_kept: [KeptPicture; 256] = [unsafe { core::mem::zeroed() }; 256];
static mut s_kept_count: usize = 0;
static mut s_kept_bytes: usize = 0;
static mut s_kept_clock: u32 = 0;
// Shared by all copies: making one for each took as long as the copy itself
static mut s_copy_dc: *mut HDC__ = ptr::null_mut::<HDC__>();

// --- Color Utilities ---
unsafe fn make_argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

unsafe fn cref_argb(c: u32, a: u8) -> u32 {
    make_argb(
        a,
        (c as usize & 255usize) as u8,
        ((c as u16 as i32 >> 8) as usize & 255usize) as u8,
        ((c >> 16) as usize & 255usize) as u8,
    )
}

fn blend_cref(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let x = ((a >> shift) & 255) as f32;
        let y = ((b >> shift) & 255) as f32;
        // Conversion to u8 saturates at the two endpoints.
        u32::from(((1.0 - t) * x + t * y + 0.5) as u8) << shift
    };
    channel(0) | channel(8) | channel(16)
}

unsafe fn lighten_cref(c: u32, t: f32) -> u32 {
    blend_cref(c, (255 | 255 << 8) as u32 | 255u32 << 16, t)
}

unsafe fn darken_cref(c: u32, t: f32) -> u32 {
    blend_cref(c, 0, t)
}

// --- Lifecycle ---
pub(crate) unsafe fn gui_icons_init() {
    memset(&raw mut gp as *mut c_void, 0, size_of::<GdiPlus>());
    gp.dll = gui_system_library(wide!("gdiplus.dll"));
    if gp.dll.is_null() {
        return;
    }
    gp.Startup = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut usize, *mut GpStartupInput, *mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdiplusStartup")));
    gp.Shutdown = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(usize)>,
    >(GetProcAddress(gp.dll, cstr!("GdiplusShutdown")));
    gp.CreateFromHDC = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut HDC__, *mut *mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipCreateFromHDC")));
    gp.DeleteGraphics = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDeleteGraphics")));
    gp.SetSmoothingMode = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipSetSmoothingMode")));
    gp.SetPixelOffsetMode = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipSetPixelOffsetMode")));
    gp.GraphicsClear = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, u32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipGraphicsClear")));
    gp.CreateSolidFill = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(u32, *mut *mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipCreateSolidFill")));
    gp.CreateLineBrush = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<
            unsafe extern "C" fn(
                *mut GpPointF,
                *mut GpPointF,
                u32,
                u32,
                i32,
                *mut *mut c_void,
            ) -> i32,
        >,
    >(GetProcAddress(gp.dll, cstr!("GdipCreateLineBrush")));
    gp.FreeBrush = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDeleteBrush")));
    gp.CreatePen1 = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(u32, f32, i32, *mut *mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipCreatePen1")));
    gp.SetPenStartCap = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipSetPenStartCap")));
    gp.SetPenEndCap = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipSetPenEndCap")));
    gp.SetPenLineJoin = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipSetPenLineJoin")));
    gp.FreePen = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDeletePen")));
    gp.CreatePath = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(i32, *mut *mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipCreatePath")));
    gp.DeletePath = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDeletePath")));
    gp.StartPathFigure = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipStartPathFigure")));
    gp.ClosePathFigure = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipClosePathFigure")));
    gp.AddPathLine = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipAddPathLine")));
    gp.AddPathLine2 = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, *mut GpPointF, i32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipAddPathLine2")));
    gp.AddPathArc = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipAddPathArc")));
    gp.AddPathBezier = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32, f32, f32, f32, f32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipAddPathBezier")));
    gp.AddPathEllipse = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipAddPathEllipse")));
    gp.AddPathRectangle = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, f32, f32, f32, f32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipAddPathRectangle")));
    gp.DrawPath = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDrawPath")));
    gp.FillPath = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipFillPath")));
    gp.DrawLine = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f32, f32, f32, f32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDrawLine")));
    gp.DrawLines = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut GpPointF, i32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDrawLines")));
    gp.DrawArc = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f32, f32, f32, f32, f32, f32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDrawArc")));
    gp.DrawEllipse = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f32, f32, f32, f32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDrawEllipse")));
    gp.FillEllipse = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void, *mut c_void, f32, f32, f32, f32) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipFillEllipse")));
    gp.CreateBitmapFromScan0 = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(i32, i32, i32, i32, *mut u8, *mut *mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipCreateBitmapFromScan0")));
    gp.GetImageGraphicsContext =
        core::mem::transmute::<
            Option<unsafe extern "C" fn() -> isize>,
            Option<unsafe extern "C" fn(*mut c_void, *mut *mut c_void) -> i32>,
        >(GetProcAddress(gp.dll, cstr!("GdipGetImageGraphicsContext")));
    gp.DisposeImage = core::mem::transmute::<
        Option<unsafe extern "C" fn() -> isize>,
        Option<unsafe extern "C" fn(*mut c_void) -> i32>,
    >(GetProcAddress(gp.dll, cstr!("GdipDisposeImage")));
    let api = gp;
    if api.Startup.is_none()
        || api.Shutdown.is_none()
        || api.CreateFromHDC.is_none()
        || api.CreateBitmapFromScan0.is_none()
        || api.GetImageGraphicsContext.is_none()
        || api.CreatePath.is_none()
        || api.CreatePen1.is_none()
        || api.CreateSolidFill.is_none()
    {
        FreeLibrary(gp.dll);
        gp.dll = ptr::null_mut::<HINSTANCE__>();
        return;
    }
    let mut r#in: GpStartupInput = unsafe { core::mem::zeroed() };
    memset(&raw mut r#in as *mut c_void, 0, size_of::<GpStartupInput>());
    r#in.GdiplusVersion = 1u32;
    if (gp.Startup).unwrap()(&raw mut gp.token, &raw mut r#in, ptr::null_mut::<c_void>()) == GP_OK {
        gp.ready = true;
    }
}

pub(crate) unsafe fn gui_icons_clear_cache() {
    {
        let mut i: i32 = 0;
        while i < s_cache_count {
            if !(*(&raw mut s_cache as *mut IconCacheEntry).wrapping_offset(i as isize))
                .hbmp
                .is_null()
            {
                DeleteObject(
                    (*(&raw mut s_cache as *mut IconCacheEntry).wrapping_offset(i as isize)).hbmp,
                );
            }
            i += 1;
        }
    }
    s_cache_count = 0;
    for i in 0..s_kept_count {
        DeleteObject(s_kept[i].hbmp.cast::<c_void>());
    }
    s_kept_count = 0;
    s_kept_bytes = 0;
}

pub(crate) unsafe fn gui_icons_shutdown() {
    gui_icons_clear_cache();
    if !s_copy_dc.is_null() {
        DeleteDC(s_copy_dc);
        s_copy_dc = ptr::null_mut::<HDC__>();
    }
    if gp.ready {
        if let Some(shutdown) = gp.Shutdown {
            shutdown(gp.token);
            gp.ready = false;
        }
    }
    if !gp.dll.is_null() {
        FreeLibrary(gp.dll);
        gp.dll = ptr::null_mut::<HINSTANCE__>();
    }
}

unsafe fn load_res_icon_sized(hinst: *mut HINSTANCE__, res_id: i32, mut px: i32) -> *mut HICON__ {
    if px < 16 {
        px = 16;
    }
    let mut hi: *mut HICON__ = ptr::null_mut::<HICON__>();
    let mut cc: *mut HINSTANCE__ = GetModuleHandleW(wide!("comctl32.dll"));
    if cc.is_null() {
        cc = gui_system_library(wide!("comctl32.dll"));
    }
    if !cc.is_null() {
        let r#fn: Option<
            unsafe extern "C" fn(*mut HINSTANCE__, *mut u16, i32, i32, *mut *mut HICON__) -> i32,
        > = core::mem::transmute::<
            Option<unsafe extern "C" fn() -> isize>,
            Option<
                unsafe extern "C" fn(
                    *mut HINSTANCE__,
                    *mut u16,
                    i32,
                    i32,
                    *mut *mut HICON__,
                ) -> i32,
            >,
        >(GetProcAddress(cc, cstr!("LoadIconWithScaleDown")));
        if r#fn.is_some()
            && (r#fn).unwrap()(
                hinst,
                res_id as u16 as usize as *mut u16,
                px,
                px,
                &raw mut hi,
            ) >= 0
            && !hi.is_null()
        {
            return hi;
        }
    }
    LoadImageW(
        hinst,
        res_id as u16 as usize as *mut u16,
        1u32,
        px,
        px,
        0u32,
    )
    .cast::<HICON__>()
}

pub(crate) unsafe fn gui_icons_load_app_icons(hinst: *mut HINSTANCE__) {
    gui_icons_free_app_icons();
    let mut cx_sm: i32 = GetSystemMetrics(49);
    let mut cx_big: i32 = GetSystemMetrics(11);
    if cx_sm < 16 {
        cx_sm = gui_dpi(16);
    }
    if cx_big < 32 {
        cx_big = gui_dpi(32);
    }
    g_hicon_small = load_res_icon_sized(hinst, 1, cx_sm);
    g_hicon_big = load_res_icon_sized(hinst, 1, cx_big);
    g_hicon_about = load_res_icon_sized(hinst, 1, gui_dpi(56));
}

pub(crate) unsafe fn gui_icons_free_app_icons() {
    if !g_hicon_big.is_null() {
        DestroyIcon(g_hicon_big);
        g_hicon_big = ptr::null_mut::<HICON__>();
    }
    if !g_hicon_small.is_null() {
        DestroyIcon(g_hicon_small);
        g_hicon_small = ptr::null_mut::<HICON__>();
    }
    if !g_hicon_about.is_null() {
        DestroyIcon(g_hicon_about);
        g_hicon_about = ptr::null_mut::<HICON__>();
    }
}

unsafe fn vx(c: *mut IconCtx, x: f32) -> f32 {
    (*c).ox + x * (*c).sc
}

unsafe fn vy(c: *mut IconCtx, y: f32) -> f32 {
    (*c).oy + y * (*c).sc
}

unsafe extern "C" fn vs(c: *mut IconCtx, s: f32) -> f32 {
    s * (*c).sc
}

unsafe fn make_round_pen(argb: u32, mut width_px: f32) -> *mut c_void {
    if width_px < 1.15f32 {
        width_px = 1.15f32;
    }
    let mut pen: *mut c_void = ptr::null_mut::<c_void>();
    if (gp.CreatePen1).unwrap()(argb, width_px, GP_UNIT_PIXEL, &raw mut pen) != GP_OK
        || pen.is_null()
    {
        return ptr::null_mut::<c_void>();
    }
    (gp.SetPenStartCap).unwrap()(pen, GP_LINECAP_ROUND);
    (gp.SetPenEndCap).unwrap()(pen, GP_LINECAP_ROUND);
    (gp.SetPenLineJoin).unwrap()(pen, GP_LINEJOIN_ROUND);
    pen
}

unsafe fn make_rrect_path(x: f32, y: f32, w: f32, h: f32, mut r: f32) -> *mut c_void {
    let mut p: *mut c_void = ptr::null_mut::<c_void>();
    if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut p) != GP_OK || p.is_null() {
        return ptr::null_mut::<c_void>();
    }
    if w <= 0.0f32 || h <= 0.0f32 {
        return p;
    }
    let max_r: f32 = (if w < h { w } else { h }) * 0.5f32;
    if r > max_r {
        r = max_r;
    }
    if r <= 0.25f32 {
        (gp.AddPathRectangle).unwrap()(p, x, y, w, h);
    } else {
        let d: f32 = r * 2.0f32;
        (gp.AddPathArc).unwrap()(p, x, y, d, d, 180.0f32, 90.0f32);
        (gp.AddPathArc).unwrap()(p, x + w - d, y, d, d, 270.0f32, 90.0f32);
        (gp.AddPathArc).unwrap()(p, x + w - d, y + h - d, d, d, 0.0f32, 90.0f32);
        (gp.AddPathArc).unwrap()(p, x, y + h - d, d, d, 90.0f32, 90.0f32);
        (gp.ClosePathFigure).unwrap()(p);
    }
    p
}

unsafe fn v_rrect_fill(c: *mut IconCtx, x: f32, y: f32, w: f32, h: f32, r: f32, br: *mut c_void) {
    let p: *mut c_void = make_rrect_path(vx(c, x), vy(c, y), vs(c, w), vs(c, h), vs(c, r));
    if !p.is_null() {
        (gp.FillPath).unwrap()((*c).g, br, p);
        (gp.DeletePath).unwrap()(p);
    }
}

unsafe fn v_rrect_stroke(
    c: *mut IconCtx,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    pen: *mut c_void,
) {
    let p: *mut c_void = make_rrect_path(vx(c, x), vy(c, y), vs(c, w), vs(c, h), vs(c, r));
    if !p.is_null() {
        (gp.DrawPath).unwrap()((*c).g, pen, p);
        (gp.DeletePath).unwrap()(p);
    }
}

unsafe fn v_line(c: *mut IconCtx, x1: f32, y1: f32, x2: f32, y2: f32, pen: *mut c_void) {
    (gp.DrawLine).unwrap()((*c).g, pen, vx(c, x1), vy(c, y1), vx(c, x2), vy(c, y2));
}

unsafe fn v_polyline(c: *mut IconCtx, xy: *mut f32, mut npts: i32, pen: *mut c_void) {
    let mut pts: [GpPointF; 16] = [unsafe { core::mem::zeroed() }; 16];
    if npts > 16 {
        npts = 16;
    }
    {
        let mut i: i32 = 0;
        while i < npts {
            (*(&raw mut pts as *mut GpPointF).wrapping_offset(i as isize)).x =
                vx(c, *xy.wrapping_offset((i * 2) as isize));
            (*(&raw mut pts as *mut GpPointF).wrapping_offset(i as isize)).y =
                vy(c, *xy.wrapping_offset((i * 2 + 1) as isize));
            i += 1;
        }
    }
    (gp.DrawLines).unwrap()((*c).g, pen, &raw mut pts as *mut GpPointF, npts);
}

unsafe fn v_circle_fill(c: *mut IconCtx, cx: f32, cy: f32, r: f32, br: *mut c_void) {
    (gp.FillEllipse).unwrap()(
        (*c).g,
        br,
        vx(c, cx - r),
        vy(c, cy - r),
        vs(c, r * 2.0f32),
        vs(c, r * 2.0f32),
    );
}

unsafe fn v_circle_stroke(c: *mut IconCtx, cx: f32, cy: f32, r: f32, pen: *mut c_void) {
    (gp.DrawEllipse).unwrap()(
        (*c).g,
        pen,
        vx(c, cx - r),
        vy(c, cy - r),
        vs(c, r * 2.0f32),
        vs(c, r * 2.0f32),
    );
}

unsafe fn v_vgrad(c: *mut IconCtx, y1: f32, y2: f32, top_col: u32, bot_col: u32) -> *mut c_void {
    let mut p1: GpPointF = GpPointF {
        x: vx(c, 12.0f32),
        y: vy(c, y1),
    };
    let mut p2: GpPointF = GpPointF {
        x: vx(c, 12.0f32),
        y: vy(c, y2),
    };
    let mut br: *mut c_void = ptr::null_mut::<c_void>();
    (gp.CreateLineBrush).unwrap()(
        &raw mut p1,
        &raw mut p2,
        top_col,
        bot_col,
        GP_WRAP_TILEFLIPXY,
        &raw mut br,
    );
    br
}

unsafe fn draw_box(
    g: *mut c_void,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rad: f32,
    fill: u32,
    border: u32,
) {
    if fill != u32::MAX {
        let mut br: *mut c_void = ptr::null_mut::<c_void>();
        if (gp.CreateSolidFill).unwrap()(cref_argb(fill, 255u8), &raw mut br) == GP_OK
            && !br.is_null()
        {
            let p: *mut c_void = make_rrect_path(x, y, w, h, rad);
            if !p.is_null() {
                (gp.FillPath).unwrap()(g, br, p);
                (gp.DeletePath).unwrap()(p);
            }
            (gp.FreeBrush).unwrap()(br);
        }
    }
    if border != u32::MAX && w >= 2.0f32 && h >= 2.0f32 {
        let mut pen: *mut c_void = ptr::null_mut::<c_void>();
        if (gp.CreatePen1).unwrap()(
            cref_argb(border, 255u8),
            1.0f32,
            GP_UNIT_PIXEL,
            &raw mut pen,
        ) == GP_OK
            && !pen.is_null()
        {
            let p: *mut c_void = make_rrect_path(
                x + 0.5f32,
                y + 0.5f32,
                w - 1.0f32,
                h - 1.0f32,
                if rad > 0.5f32 { rad - 0.5f32 } else { 0.0f32 },
            );
            if !p.is_null() {
                (gp.DrawPath).unwrap()(g, pen, p);
                (gp.DeletePath).unwrap()(p);
            }
            (gp.FreePen).unwrap()(pen);
        }
    }
}

// The picture for `key`, drawn first if it is not there yet. Null if it is too large to keep.
unsafe fn kept_picture(
    key: [u32; 6],
    w: i32,
    h: i32,
    draw: impl FnOnce(*mut c_void),
) -> *mut HBITMAP__ {
    let kept: &mut [KeptPicture; 256] = &mut *(&raw mut s_kept);
    s_kept_clock = s_kept_clock.wrapping_add(1);
    if let Some(hit) = kept[..s_kept_count].iter_mut().find(|k| k.key == key) {
        hit.used = s_kept_clock;
        return hit.hbmp;
    }
    // Windows gives each picture whole memory pages
    let bytes: usize = (w as usize * h as usize * 4).next_multiple_of(4096);
    if bytes > KEPT_BYTES / 8 {
        return ptr::null_mut::<HBITMAP__>();
    }
    let hbmp: *mut HBITMAP__ = render_to_dib(w, h, draw);
    if hbmp.is_null() {
        return hbmp;
    }
    while s_kept_count == kept.len() || s_kept_bytes + bytes > KEPT_BYTES {
        let oldest: usize = (0..s_kept_count).min_by_key(|&i| kept[i].used).unwrap_or(0);
        DeleteObject(kept[oldest].hbmp.cast::<c_void>());
        s_kept_bytes -= kept[oldest].bytes;
        s_kept_count -= 1;
        kept[oldest] = kept[s_kept_count];
    }
    kept[s_kept_count] = KeptPicture {
        key,
        hbmp,
        bytes,
        used: s_kept_clock,
    };
    s_kept_count += 1;
    s_kept_bytes += bytes;
    hbmp
}

// Copy a part of a picture that may be see-through in places
unsafe fn blend_picture(
    hdc: *mut HDC__,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    hbmp: *mut HBITMAP__,
    from_x: i32,
) {
    if s_copy_dc.is_null() {
        s_copy_dc = CreateCompatibleDC(ptr::null_mut::<HDC__>());
    }
    let old: *mut c_void = SelectObject(s_copy_dc, hbmp.cast::<c_void>());
    let bf: _BLENDFUNCTION = _BLENDFUNCTION {
        BlendOp: 0u8,
        BlendFlags: 0u8,
        SourceConstantAlpha: 255u8,
        AlphaFormat: 1u8,
    };
    AlphaBlend(hdc, x, y, w, h, s_copy_dc, from_x, 0, w, h, bf);
    SelectObject(s_copy_dc, old);
}

pub(crate) unsafe fn gui_gdip_fill_round_rect(
    hdc: *mut HDC__,
    rc: *mut tagRECT,
    rad: f32,
    fill: u32,
    border: u32,
) -> bool {
    if !gp.ready || rc.is_null() {
        return false;
    }
    let w: i32 = (*rc).right - (*rc).left;
    let h: i32 = (*rc).bottom - (*rc).top;
    if w <= 0 || h <= 0 {
        return true;
    }
    // A box is plain between its rounded ends, so keep only those and use them for every width
    let ends: i32 = w.min(2 * (rad as i32 + 1));
    let key: [u32; 6] = [0, ends as u32, h as u32, rad.to_bits(), fill, border];
    let pic: *mut HBITMAP__ = kept_picture(key, ends, h, |g| {
        draw_box(g, 0.0f32, 0.0f32, ends as f32, h as f32, rad, fill, border)
    });
    if !pic.is_null() {
        if ends == w {
            blend_picture(hdc, (*rc).left, (*rc).top, w, h, pic, 0);
            return true;
        }
        let end: i32 = ends / 2;
        blend_picture(hdc, (*rc).left, (*rc).top, end, h, pic, 0);
        blend_picture(hdc, (*rc).right - end, (*rc).top, end, h, pic, end);
        let mut mid: tagRECT = tagRECT {
            left: (*rc).left + end,
            right: (*rc).right - end,
            ..*rc
        };
        if border != u32::MAX && h >= 2 {
            mid.bottom = mid.top + 1;
            gui_fill_rect(hdc, &raw mut mid, border);
            mid.top = (*rc).bottom - 1;
            mid.bottom = (*rc).bottom;
            gui_fill_rect(hdc, &raw mut mid, border);
            mid.top = (*rc).top + 1;
            mid.bottom = (*rc).bottom - 1;
        }
        if fill != u32::MAX {
            gui_fill_rect(hdc, &raw mut mid, fill);
        }
        return true;
    }
    if RectVisible(hdc, rc) == 0 {
        return true;
    }
    let mut g: *mut c_void = ptr::null_mut::<c_void>();
    if (gp.CreateFromHDC).unwrap()(hdc, &raw mut g) != GP_OK || g.is_null() {
        return false;
    }
    (gp.SetSmoothingMode).unwrap()(g, GP_SMOOTH_ANTIALIAS);
    (gp.SetPixelOffsetMode).unwrap()(g, GP_PIXELOFFSET_HQ);
    draw_box(
        g,
        (*rc).left as f32,
        (*rc).top as f32,
        w as f32,
        h as f32,
        rad,
        fill,
        border,
    );
    (gp.DeleteGraphics).unwrap()(g);
    true
}

// The bar in the Ratio column, finished on the color of its row
pub(crate) unsafe fn gui_draw_ratio_bar(
    hdc: *mut HDC__,
    track: *mut tagRECT,
    filled: i32,
    color: u32,
    bg: u32,
) {
    let w: i32 = (*track).right - (*track).left;
    let h: i32 = (*track).bottom - (*track).top;
    let key: [u32; 6] = [1, w as u32, h as u32, filled as u32, color, bg];
    let pic: *mut HBITMAP__ = if gp.ready {
        kept_picture(key, w, h, |g| {
            let (fw, fh) = (w as f32, h as f32);
            (gp.GraphicsClear).unwrap()(g, cref_argb(bg, 255u8));
            let (elevated, border) = (g_theme.bg_elevated, g_theme.border);
            draw_box(g, 0.0f32, 0.0f32, fw, fh, gui_dpi(3) as f32, elevated, border);
            if filled > 0 {
                let (fw, fh) = (filled as f32, fh - 2.0f32);
                draw_box(g, 1.0f32, 1.0f32, fw, fh, gui_dpi(2) as f32, color, u32::MAX);
            }
        })
    } else {
        ptr::null_mut::<HBITMAP__>()
    };
    if pic.is_null() {
        gui_fill_round_rect(hdc, track, gui_dpi(3), g_theme.bg_elevated, g_theme.border);
        if filled > 0 {
            let mut fill: tagRECT = tagRECT {
                left: (*track).left + 1,
                top: (*track).top + 1,
                right: (*track).left + 1 + filled,
                bottom: (*track).bottom - 1,
            };
            gui_fill_round_rect(hdc, &raw mut fill, gui_dpi(2), color, u32::MAX);
        }
        return;
    }
    blend_picture(hdc, (*track).left, (*track).top, w, h, pic, 0);
}

// Polished Studio-Grade 24x24 Vector Icon Library
unsafe fn draw_doc_shell(
    c: *mut IconCtx,
    fill_br: *mut c_void,
    fold_br: *mut c_void,
    pen: *mut c_void,
) {
    // Dog-eared document path (x: 4.5..19.5, y: 2.5..21.5, fold=5.0)
    let mut p: *mut c_void = ptr::null_mut::<c_void>();
    if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut p) == GP_OK && !p.is_null() {
        let r: f32 = vs(c, 1.8f32);
        let d: f32 = r * 2.0f32;
        let x0: f32 = vx(c, 4.5f32);
        let x1: f32 = vx(c, 19.5f32);
        let y0: f32 = vy(c, 2.5f32);
        let y1: f32 = vy(c, 21.5f32);
        let fx: f32 = vx(c, 14.3f32);
        let fy: f32 = vy(c, 7.7f32);
        (gp.AddPathArc).unwrap()(p, x0, y0, d, d, 180.0f32, 90.0f32);
        (gp.AddPathLine).unwrap()(p, x0 + r, y0, fx, y0);
        (gp.AddPathLine).unwrap()(p, fx, y0, x1, fy);
        (gp.AddPathLine).unwrap()(p, x1, fy, x1, y1 - r);
        (gp.AddPathArc).unwrap()(p, x1 - d, y1 - d, d, d, 0.0f32, 90.0f32);
        (gp.AddPathLine).unwrap()(p, x1 - r, y1, x0 + r, y1);
        (gp.AddPathArc).unwrap()(p, x0, y1 - d, d, d, 90.0f32, 90.0f32);
        (gp.ClosePathFigure).unwrap()(p);
        if !fill_br.is_null() {
            (gp.FillPath).unwrap()((*c).g, fill_br, p);
        }
        if !pen.is_null() {
            (gp.DrawPath).unwrap()((*c).g, pen, p);
        }
        (gp.DeletePath).unwrap()(p);
    }
    // Dog-ear fold corner
    let mut fp: *mut c_void = ptr::null_mut::<c_void>();
    if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut fp) == GP_OK && !fp.is_null() {
        let mut pts: [GpPointF; 3] = [
            GpPointF {
                x: vx(c, 14.3f32),
                y: vy(c, 2.5f32),
            },
            GpPointF {
                x: vx(c, 14.3f32),
                y: vy(c, 7.7f32),
            },
            GpPointF {
                x: vx(c, 19.5f32),
                y: vy(c, 7.7f32),
            },
        ];
        (gp.AddPathLine2).unwrap()(fp, &raw mut pts as *mut GpPointF, 3);
        (gp.ClosePathFigure).unwrap()(fp);
        if !fold_br.is_null() {
            (gp.FillPath).unwrap()((*c).g, fold_br, fp);
        }
        (gp.DeletePath).unwrap()(fp);
    }
    if !pen.is_null() {
        let mut fold_xy: [f32; 6] = [14.3f32, 2.8f32, 14.3f32, 7.7f32, 19.2f32, 7.7f32];
        v_polyline(c, &raw mut fold_xy as *mut f32, 3, pen);
    }
}

unsafe fn render_icon_gdip(g: *mut c_void, ox: f32, oy: f32, sz: f32, icon_id: i32, col: u32) {
    let mut ctx: IconCtx = IconCtx {
        g,
        ox,
        oy,
        sc: sz / 24.0f32,
    };
    let c: *mut IconCtx = &raw mut ctx;
    // Optical stroke weight: crisp & balanced across 14px..32px
    let sw: f32 = vs(c, if sz <= 16.5f32 { 2.05f32 } else { 1.85f32 });
    let sw_thin: f32 = vs(c, if sz <= 16.5f32 { 1.65f32 } else { 1.5f32 });
    let tint_a: u8 = (if g_theme.is_dark { 44 } else { 34 }) as u8;
    let tint_hi: u8 = (if g_theme.is_dark { 72 } else { 54 }) as u8;
    let pen: *mut c_void = make_round_pen(cref_argb(col, 255u8), sw);
    let pen_thin: *mut c_void = make_round_pen(cref_argb(col, 235u8), sw_thin);
    let mut br_solid: *mut c_void = ptr::null_mut::<c_void>();
    let mut br_tint: *mut c_void = ptr::null_mut::<c_void>();
    let mut br_hi: *mut c_void = ptr::null_mut::<c_void>();
    (gp.CreateSolidFill).unwrap()(cref_argb(col, 255u8), &raw mut br_solid);
    (gp.CreateSolidFill).unwrap()(cref_argb(col, tint_a), &raw mut br_tint);
    (gp.CreateSolidFill).unwrap()(cref_argb(col, tint_hi), &raw mut br_hi);
    match icon_id {
        VICON_ADD => {
            // Sleek archive box with crisp single-seam lid & centered '+'
            v_rrect_fill(c, 3.6f32, 8.2f32, 16.8f32, 12.2f32, 2.4f32, br_tint);
            v_rrect_fill(c, 2.6f32, 4.0f32, 18.8f32, 4.2f32, 1.5f32, br_hi);
            // Open-top U-body under the lid so the lid bottom stroke isn't doubled
            let mut bp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut bp) == GP_OK && !bp.is_null() {
                let x0: f32 = vx(c, 3.8f32);
                let x1: f32 = vx(c, 20.2f32);
                let yt: f32 = vy(c, 8.4f32);
                let yb: f32 = vy(c, 20.3f32);
                let r: f32 = vs(c, 2.4f32);
                let d: f32 = r * 2.0f32;
                (gp.AddPathLine).unwrap()(bp, x0, yt, x0, yb - r);
                (gp.AddPathArc).unwrap()(bp, x0, yb - d, d, d, 180.0f32, -90.0f32);
                (gp.AddPathLine).unwrap()(bp, x0 + r, yb, x1 - r, yb);
                (gp.AddPathArc).unwrap()(bp, x1 - d, yb - d, d, d, 90.0f32, -90.0f32);
                (gp.AddPathLine).unwrap()(bp, x1, yb - r, x1, yt);
                (gp.DrawPath).unwrap()((*c).g, pen, bp);
                (gp.DeletePath).unwrap()(bp);
            }
            v_rrect_stroke(c, 2.6f32, 4.0f32, 18.8f32, 4.2f32, 1.5f32, pen);
            // Crisp '+' centered inside the package
            v_line(c, 12.0f32, 11.4f32, 12.0f32, 17.4f32, pen);
            v_line(c, 9.0f32, 14.4f32, 15.0f32, 14.4f32, pen);
        }
        VICON_EXTRACT => {
            // Seamless flat-top U-tray gradient fill + smooth U-tray stroke + upward arrow
            let mut tp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut tp) == GP_OK && !tp.is_null() {
                let x0: f32 = vx(c, 3.8f32);
                let x1: f32 = vx(c, 20.2f32);
                let yt: f32 = vy(c, 14.0f32);
                let yb: f32 = vy(c, 20.2f32);
                let r: f32 = vs(c, 2.5f32);
                let d: f32 = r * 2.0f32;
                (gp.AddPathLine).unwrap()(tp, x0, yt, x0, yb - r);
                (gp.AddPathArc).unwrap()(tp, x0, yb - d, d, d, 180.0f32, -90.0f32);
                (gp.AddPathLine).unwrap()(tp, x0 + r, yb, x1 - r, yb);
                (gp.AddPathArc).unwrap()(tp, x1 - d, yb - d, d, d, 90.0f32, -90.0f32);
                (gp.AddPathLine).unwrap()(tp, x1, yb - r, x1, yt);
                let tray_fill: *mut c_void = v_vgrad(
                    c,
                    14.0f32,
                    20.2f32,
                    cref_argb(col, 8u8),
                    cref_argb(col, tint_hi),
                );
                if !tray_fill.is_null() {
                    (gp.FillPath).unwrap()((*c).g, tray_fill, tp);
                    (gp.FreeBrush).unwrap()(tray_fill);
                }
                (gp.DrawPath).unwrap()((*c).g, pen, tp);
                (gp.DeletePath).unwrap()(tp);
            }
            // Upward extraction arrow
            v_line(c, 12.0f32, 15.5f32, 12.0f32, 4.4f32, pen);
            let mut chev: [f32; 6] = [7.4f32, 8.9f32, 12.0f32, 4.3f32, 16.6f32, 8.9f32];
            v_polyline(c, &raw mut chev as *mut f32, 3, pen);
        }
        VICON_TEST => {
            // Sculpted symmetric cubic-Bezier shield + centered checkmark
            let mut sp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut sp) == GP_OK && !sp.is_null() {
                (gp.AddPathBezier).unwrap()(
                    sp,
                    vx(c, 12.0f32),
                    vy(c, 2.6f32),
                    vx(c, 15.0f32),
                    vy(c, 4.4f32),
                    vx(c, 17.6f32),
                    vy(c, 5.1f32),
                    vx(c, 19.6f32),
                    vy(c, 5.5f32),
                );
                (gp.AddPathBezier).unwrap()(
                    sp,
                    vx(c, 19.6f32),
                    vy(c, 5.5f32),
                    vx(c, 19.8f32),
                    vy(c, 13.4f32),
                    vx(c, 16.9f32),
                    vy(c, 18.6f32),
                    vx(c, 12.0f32),
                    vy(c, 21.3f32),
                );
                (gp.AddPathBezier).unwrap()(
                    sp,
                    vx(c, 12.0f32),
                    vy(c, 21.3f32),
                    vx(c, 7.1f32),
                    vy(c, 18.6f32),
                    vx(c, 4.2f32),
                    vy(c, 13.4f32),
                    vx(c, 4.4f32),
                    vy(c, 5.5f32),
                );
                (gp.AddPathBezier).unwrap()(
                    sp,
                    vx(c, 4.4f32),
                    vy(c, 5.5f32),
                    vx(c, 6.4f32),
                    vy(c, 5.1f32),
                    vx(c, 9.0f32),
                    vy(c, 4.4f32),
                    vx(c, 12.0f32),
                    vy(c, 2.6f32),
                );
                (gp.ClosePathFigure).unwrap()(sp);
                (gp.FillPath).unwrap()((*c).g, br_tint, sp);
                (gp.DrawPath).unwrap()((*c).g, pen, sp);
                (gp.DeletePath).unwrap()(sp);
            }
            let mut chk: [f32; 6] = [8.6f32, 12.2f32, 11.0f32, 14.7f32, 15.8f32, 9.6f32];
            v_polyline(c, &raw mut chk as *mut f32, 3, pen);
        }
        VICON_VIEW => {
            // Graceful cubic-Bezier almond eye + iris ring + specular highlight
            let mut ep: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut ep) == GP_OK && !ep.is_null() {
                (gp.AddPathBezier).unwrap()(
                    ep,
                    vx(c, 2.3f32),
                    vy(c, 12.0f32),
                    vx(c, 5.6f32),
                    vy(c, 5.6f32),
                    vx(c, 18.4f32),
                    vy(c, 5.6f32),
                    vx(c, 21.7f32),
                    vy(c, 12.0f32),
                );
                (gp.AddPathBezier).unwrap()(
                    ep,
                    vx(c, 21.7f32),
                    vy(c, 12.0f32),
                    vx(c, 18.4f32),
                    vy(c, 18.4f32),
                    vx(c, 5.6f32),
                    vy(c, 18.4f32),
                    vx(c, 2.3f32),
                    vy(c, 12.0f32),
                );
                (gp.ClosePathFigure).unwrap()(ep);
                (gp.FillPath).unwrap()((*c).g, br_tint, ep);
                (gp.DrawPath).unwrap()((*c).g, pen, ep);
                (gp.DeletePath).unwrap()(ep);
            }
            v_circle_fill(c, 12.0f32, 12.0f32, 3.6f32, br_hi);
            v_circle_stroke(c, 12.0f32, 12.0f32, 3.5f32, pen);
            v_circle_fill(c, 12.0f32, 12.0f32, 1.45f32, br_solid);
        }
        VICON_CONVERT => {
            // Top arrow pointing right (y = 7.6)
            v_line(c, 4.4f32, 7.6f32, 19.4f32, 7.6f32, pen);
            let mut top_c: [f32; 6] = [15.6f32, 4.1f32, 19.5f32, 7.6f32, 15.6f32, 11.1f32];
            v_polyline(c, &raw mut top_c as *mut f32, 3, pen);
            // Bottom arrow pointing left (y = 16.4)
            v_line(c, 19.6f32, 16.4f32, 4.6f32, 16.4f32, pen);
            let mut bot_c: [f32; 6] = [8.4f32, 12.9f32, 4.5f32, 16.4f32, 8.4f32, 19.9f32];
            v_polyline(c, &raw mut bot_c as *mut f32, 3, pen);
        }
        VICON_INFO => {
            // Smooth circular badge + crisp centered 'i'
            v_circle_fill(c, 12.0f32, 12.0f32, 9.2f32, br_tint);
            v_circle_stroke(c, 12.0f32, 12.0f32, 9.2f32, pen);
            v_line(c, 12.0f32, 11.3f32, 12.0f32, 16.5f32, pen);
            v_circle_fill(c, 12.0f32, 7.8f32, 1.25f32, br_solid);
        }
        VICON_INSPECTOR => {
            // Modern split-pane inspector window
            v_rrect_fill(c, 14.6f32, 4.2f32, 6.2f32, 15.6f32, 1.8f32, br_hi);
            v_rrect_stroke(c, 3.2f32, 4.2f32, 17.6f32, 15.6f32, 2.5f32, pen);
            v_line(c, 14.5f32, 4.4f32, 14.5f32, 19.6f32, pen);
            // Subtle metadata lines in inspector column
            v_line(c, 16.7f32, 8.6f32, 18.8f32, 8.6f32, pen_thin);
            v_line(c, 16.7f32, 12.0f32, 18.8f32, 12.0f32, pen_thin);
            v_line(c, 16.7f32, 15.4f32, 18.2f32, 15.4f32, pen_thin);
        }
        VICON_SHELL => {
            // Windows Explorer right-click menu card
            v_rrect_fill(c, 4.2f32, 3.2f32, 15.6f32, 17.6f32, 2.6f32, br_tint);
            // Highlighted active row inside menu
            v_rrect_fill(c, 6.2f32, 6.2f32, 11.6f32, 3.6f32, 1.2f32, br_hi);
            v_rrect_stroke(c, 4.2f32, 3.2f32, 15.6f32, 17.6f32, 2.6f32, pen);
            v_line(c, 7.6f32, 8.0f32, 15.6f32, 8.0f32, pen_thin);
            v_line(c, 7.6f32, 12.4f32, 16.2f32, 12.4f32, pen_thin);
            v_line(c, 7.6f32, 16.2f32, 13.4f32, 16.2f32, pen_thin);
        }
        VICON_SETTINGS => {
            // Clean 8-tooth Fluent gear
            let tp: *mut c_void = make_round_pen(cref_argb(col, 255u8), vs(c, 2.5f32));
            if !tp.is_null() {
                for k in 0..8 {
                    let ang: f32 = k as f32 * core::f32::consts::FRAC_PI_4;
                    let ca: f32 = cosf(ang);
                    let sa: f32 = sinf(ang);
                    v_line(
                        c,
                        12.0f32 + ca * 6.8f32,
                        12.0f32 + sa * 6.8f32,
                        12.0f32 + ca * 9.3f32,
                        12.0f32 + sa * 9.3f32,
                        tp,
                    );
                }
                (gp.FreePen).unwrap()(tp);
            }
            v_circle_fill(c, 12.0f32, 12.0f32, 6.4f32, br_tint);
            v_circle_stroke(c, 12.0f32, 12.0f32, 6.4f32, pen);
            v_circle_fill(c, 12.0f32, 12.0f32, 2.6f32, br_hi);
            v_circle_stroke(c, 12.0f32, 12.0f32, 2.6f32, pen);
        }
        VICON_THEME => {
            // System / Auto contrast emblem: smooth circle + right filled semicircle
            v_circle_fill(c, 12.0f32, 12.0f32, 8.8f32, br_tint);
            let mut hp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut hp) == GP_OK && !hp.is_null() {
                (gp.AddPathArc).unwrap()(
                    hp,
                    vx(c, 3.2f32),
                    vy(c, 3.2f32),
                    vs(c, 17.6f32),
                    vs(c, 17.6f32),
                    -90.0f32,
                    180.0f32,
                );
                (gp.ClosePathFigure).unwrap()(hp);
                (gp.FillPath).unwrap()((*c).g, br_solid, hp);
                (gp.DeletePath).unwrap()(hp);
            }
            v_circle_stroke(c, 12.0f32, 12.0f32, 8.8f32, pen);
        }
        VICON_THEME_LIGHT => {
            // Crisp radiant sun (Light mode)
            v_circle_fill(c, 12.0f32, 12.0f32, 4.3f32, br_hi);
            v_circle_stroke(c, 12.0f32, 12.0f32, 4.3f32, pen);
            for k in 0..8 {
                let ang: f32 = k as f32 * core::f32::consts::FRAC_PI_4;
                let ca: f32 = cosf(ang);
                let sa: f32 = sinf(ang);
                v_line(
                    c,
                    12.0f32 + ca * 7.2f32,
                    12.0f32 + sa * 7.2f32,
                    12.0f32 + ca * 9.6f32,
                    12.0f32 + sa * 9.6f32,
                    pen,
                );
            }
        }
        VICON_THEME_DARK => {
            // Sculpted crescent moon + crisp star accent (Dark mode)
            let mut mp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut mp) == GP_OK && !mp.is_null() {
                (gp.AddPathArc).unwrap()(
                    mp,
                    vx(c, 3.6f32),
                    vy(c, 3.6f32),
                    vs(c, 16.8f32),
                    vs(c, 16.8f32),
                    25.0f32,
                    238.0f32,
                );
                (gp.AddPathBezier).unwrap()(
                    mp,
                    vx(c, 10.98f32),
                    vy(c, 3.66f32),
                    vx(c, 9.2f32),
                    vy(c, 10.6f32),
                    vx(c, 13.4f32),
                    vy(c, 14.8f32),
                    vx(c, 19.61f32),
                    vy(c, 15.55f32),
                );
                (gp.ClosePathFigure).unwrap()(mp);
                (gp.FillPath).unwrap()((*c).g, br_tint, mp);
                (gp.DrawPath).unwrap()((*c).g, pen, mp);
                (gp.DeletePath).unwrap()(mp);
            }
            // Tiny crisp sparkle star in top-right
            v_circle_fill(c, 17.6f32, 6.4f32, 1.35f32, br_solid);
        }
        VICON_BACK => {
            v_line(c, 19.0f32, 12.0f32, 5.4f32, 12.0f32, pen);
            let mut chev: [f32; 6] = [11.2f32, 6.2f32, 5.2f32, 12.0f32, 11.2f32, 17.8f32];
            v_polyline(c, &raw mut chev as *mut f32, 3, pen);
        }
        VICON_UP => {
            v_line(c, 12.0f32, 19.0f32, 12.0f32, 5.4f32, pen);
            let mut chev: [f32; 6] = [6.2f32, 11.2f32, 12.0f32, 5.2f32, 17.8f32, 11.2f32];
            v_polyline(c, &raw mut chev as *mut f32, 3, pen);
        }
        VICON_HOME => {
            // Clean architectural house with rounded roof & door recess
            let mut hp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut hp) == GP_OK && !hp.is_null() {
                let mut pts: [GpPointF; 5] = [
                    GpPointF {
                        x: vx(c, 5.2f32),
                        y: vy(c, 10.6f32),
                    },
                    GpPointF {
                        x: vx(c, 12.0f32),
                        y: vy(c, 4.6f32),
                    },
                    GpPointF {
                        x: vx(c, 18.8f32),
                        y: vy(c, 10.6f32),
                    },
                    GpPointF {
                        x: vx(c, 18.8f32),
                        y: vy(c, 19.8f32),
                    },
                    GpPointF {
                        x: vx(c, 5.2f32),
                        y: vy(c, 19.8f32),
                    },
                ];
                (gp.AddPathLine2).unwrap()(hp, &raw mut pts as *mut GpPointF, 5);
                (gp.ClosePathFigure).unwrap()(hp);
                (gp.FillPath).unwrap()((*c).g, br_tint, hp);
                (gp.DeletePath).unwrap()(hp);
            }
            let mut roof: [f32; 6] = [3.2f32, 11.2f32, 12.0f32, 3.8f32, 20.8f32, 11.2f32];
            v_polyline(c, &raw mut roof as *mut f32, 3, pen);
            let mut wall: [f32; 8] = [
                5.4f32, 10.4f32, 5.4f32, 19.8f32, 18.6f32, 19.8f32, 18.6f32, 10.4f32,
            ];
            v_polyline(c, &raw mut wall as *mut f32, 4, pen);
            // Door
            v_rrect_fill(c, 9.8f32, 13.8f32, 4.4f32, 6.0f32, 1.0f32, br_hi);
            let mut door: [f32; 8] = [
                9.8f32, 19.8f32, 9.8f32, 14.2f32, 14.2f32, 14.2f32, 14.2f32, 19.8f32,
            ];
            v_polyline(c, &raw mut door as *mut f32, 4, pen_thin);
        }
        VICON_REFRESH => {
            // Classic clockwise circular refresh arc ending cleanly at upper-right arrowhead
            (gp.DrawArc).unwrap()(
                (*c).g,
                pen,
                vx(c, 4.6f32),
                vy(c, 4.6f32),
                vs(c, 14.8f32),
                vs(c, 14.8f32),
                32.0f32,
                286.0f32,
            );
            let mut ah: [f32; 6] = [17.8f32, 4.0f32, 17.8f32, 8.0f32, 13.8f32, 8.0f32];
            v_polyline(c, &raw mut ah as *mut f32, 3, pen);
        }
        VICON_FOLDER => {
            // Authentic Windows 11 Fluent two-tone layered folder!
            let c_back: u32 = darken_cref(col, 0.22f32);
            let c_top: u32 = lighten_cref(col, 0.18f32);
            let c_bot: u32 = darken_cref(col, 0.08f32);
            let mut br_back: *mut c_void = ptr::null_mut::<c_void>();
            let br_front: *mut c_void = v_vgrad(
                c,
                8.2f32,
                20.4f32,
                cref_argb(c_top, 255u8),
                cref_argb(c_bot, 255u8),
            );
            (gp.CreateSolidFill).unwrap()(cref_argb(c_back, 255u8), &raw mut br_back);
            // Back tab silhouette
            let mut bp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut bp) == GP_OK && !bp.is_null() {
                let r: f32 = vs(c, 2.0f32);
                let d: f32 = r * 2.0f32;
                (gp.AddPathArc).unwrap()(bp, vx(c, 2.2f32), vy(c, 4.2f32), d, d, 180.0f32, 90.0f32);
                (gp.AddPathLine).unwrap()(
                    bp,
                    vx(c, 4.2f32),
                    vy(c, 4.2f32),
                    vx(c, 9.2f32),
                    vy(c, 4.2f32),
                );
                (gp.AddPathLine).unwrap()(
                    bp,
                    vx(c, 9.2f32),
                    vy(c, 4.2f32),
                    vx(c, 11.4f32),
                    vy(c, 6.8f32),
                );
                (gp.AddPathLine).unwrap()(
                    bp,
                    vx(c, 11.4f32),
                    vy(c, 6.8f32),
                    vx(c, 19.8f32),
                    vy(c, 6.8f32),
                );
                (gp.AddPathArc).unwrap()(
                    bp,
                    vx(c, 17.8f32),
                    vy(c, 6.8f32),
                    d,
                    d,
                    270.0f32,
                    90.0f32,
                );
                (gp.AddPathLine).unwrap()(
                    bp,
                    vx(c, 21.8f32),
                    vy(c, 8.8f32),
                    vx(c, 21.8f32),
                    vy(c, 18.0f32),
                );
                (gp.AddPathLine).unwrap()(
                    bp,
                    vx(c, 21.8f32),
                    vy(c, 18.0f32),
                    vx(c, 2.2f32),
                    vy(c, 18.0f32),
                );
                (gp.ClosePathFigure).unwrap()(bp);
                if !br_back.is_null() {
                    (gp.FillPath).unwrap()((*c).g, br_back, bp);
                }
                (gp.DeletePath).unwrap()(bp);
            }
            // Front flap with smooth vertical gradient
            if !br_front.is_null() {
                v_rrect_fill(c, 2.2f32, 8.2f32, 19.6f32, 11.8f32, 2.2f32, br_front);
                (gp.FreeBrush).unwrap()(br_front);
            }
            // Crisp subtle top specular edge highlight on front flap
            let hi_pen: *mut c_void =
                make_round_pen(make_argb(120u8, 255u8, 255u8, 255u8), vs(c, 1.0f32));
            if !hi_pen.is_null() {
                v_line(c, 4.2f32, 8.9f32, 19.8f32, 8.9f32, hi_pen);
                (gp.FreePen).unwrap()(hi_pen);
            }
            if !br_back.is_null() {
                (gp.FreeBrush).unwrap()(br_back);
            }
        }
        VICON_FOLDER_UP => {
            // Clean folder outline with bold return-up arrow inside
            let mut fp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut fp) == GP_OK && !fp.is_null() {
                let r: f32 = vs(c, 2.0f32);
                let d: f32 = r * 2.0f32;
                (gp.AddPathArc).unwrap()(fp, vx(c, 2.6f32), vy(c, 4.6f32), d, d, 180.0f32, 90.0f32);
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 4.6f32),
                    vy(c, 4.6f32),
                    vx(c, 9.4f32),
                    vy(c, 4.6f32),
                );
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 9.4f32),
                    vy(c, 4.6f32),
                    vx(c, 11.4f32),
                    vy(c, 7.0f32),
                );
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 11.4f32),
                    vy(c, 7.0f32),
                    vx(c, 19.4f32),
                    vy(c, 7.0f32),
                );
                (gp.AddPathArc).unwrap()(
                    fp,
                    vx(c, 17.4f32),
                    vy(c, 7.0f32),
                    d,
                    d,
                    270.0f32,
                    90.0f32,
                );
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 21.4f32),
                    vy(c, 9.0f32),
                    vx(c, 21.4f32),
                    vy(c, 17.4f32),
                );
                (gp.AddPathArc).unwrap()(fp, vx(c, 17.4f32), vy(c, 15.4f32), d, d, 0.0f32, 90.0f32);
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 19.4f32),
                    vy(c, 19.4f32),
                    vx(c, 4.6f32),
                    vy(c, 19.4f32),
                );
                (gp.AddPathArc).unwrap()(fp, vx(c, 2.6f32), vy(c, 15.4f32), d, d, 90.0f32, 90.0f32);
                (gp.ClosePathFigure).unwrap()(fp);
                (gp.FillPath).unwrap()((*c).g, br_tint, fp);
                (gp.DrawPath).unwrap()((*c).g, pen_thin, fp);
                (gp.DeletePath).unwrap()(fp);
            }
            // Crisp up-arrow centered in folder
            v_line(c, 12.0f32, 16.4f32, 12.0f32, 10.6f32, pen);
            let mut ch: [f32; 6] = [9.2f32, 13.2f32, 12.0f32, 10.4f32, 14.8f32, 13.2f32];
            v_polyline(c, &raw mut ch as *mut f32, 3, pen);
        }
        VICON_DESKTOP => {
            v_rrect_fill(c, 3.0f32, 4.2f32, 18.0f32, 11.6f32, 2.2f32, br_tint);
            v_rrect_stroke(c, 3.0f32, 4.2f32, 18.0f32, 11.6f32, 2.2f32, pen);
            v_line(c, 12.0f32, 16.0f32, 12.0f32, 19.6f32, pen);
            v_line(c, 8.2f32, 19.8f32, 15.8f32, 19.8f32, pen);
        }
        VICON_DOCUMENTS => {
            draw_doc_shell(c, br_tint, br_hi, pen);
            v_line(c, 8.0f32, 11.6f32, 16.0f32, 11.6f32, pen_thin);
            v_line(c, 8.0f32, 14.8f32, 16.0f32, 14.8f32, pen_thin);
            v_line(c, 8.0f32, 18.0f32, 13.2f32, 18.0f32, pen_thin);
        }
        VICON_DOWNLOADS => {
            let mut tp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut tp) == GP_OK && !tp.is_null() {
                let x0: f32 = vx(c, 4.0f32);
                let x1: f32 = vx(c, 20.0f32);
                let yt: f32 = vy(c, 14.6f32);
                let yb: f32 = vy(c, 20.0f32);
                let r: f32 = vs(c, 2.4f32);
                let d: f32 = r * 2.0f32;
                (gp.AddPathLine).unwrap()(tp, x0, yt, x0, yb - r);
                (gp.AddPathArc).unwrap()(tp, x0, yb - d, d, d, 180.0f32, -90.0f32);
                (gp.AddPathLine).unwrap()(tp, x0 + r, yb, x1 - r, yb);
                (gp.AddPathArc).unwrap()(tp, x1 - d, yb - d, d, d, 90.0f32, -90.0f32);
                (gp.AddPathLine).unwrap()(tp, x1, yb - r, x1, yt);
                (gp.DrawPath).unwrap()((*c).g, pen, tp);
                (gp.DeletePath).unwrap()(tp);
            }
            v_line(c, 12.0f32, 4.4f32, 12.0f32, 15.2f32, pen);
            let mut chev: [f32; 6] = [7.6f32, 11.0f32, 12.0f32, 15.4f32, 16.4f32, 11.0f32];
            v_polyline(c, &raw mut chev as *mut f32, 3, pen);
        }
        VICON_WORKSPACE => {
            // Sleek folder with crisp code chevron '>' inside
            let mut fp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut fp) == GP_OK && !fp.is_null() {
                let r: f32 = vs(c, 2.0f32);
                let d: f32 = r * 2.0f32;
                (gp.AddPathArc).unwrap()(fp, vx(c, 2.6f32), vy(c, 4.6f32), d, d, 180.0f32, 90.0f32);
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 4.6f32),
                    vy(c, 4.6f32),
                    vx(c, 9.4f32),
                    vy(c, 4.6f32),
                );
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 9.4f32),
                    vy(c, 4.6f32),
                    vx(c, 11.4f32),
                    vy(c, 7.0f32),
                );
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 11.4f32),
                    vy(c, 7.0f32),
                    vx(c, 19.4f32),
                    vy(c, 7.0f32),
                );
                (gp.AddPathArc).unwrap()(
                    fp,
                    vx(c, 17.4f32),
                    vy(c, 7.0f32),
                    d,
                    d,
                    270.0f32,
                    90.0f32,
                );
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 21.4f32),
                    vy(c, 9.0f32),
                    vx(c, 21.4f32),
                    vy(c, 17.4f32),
                );
                (gp.AddPathArc).unwrap()(fp, vx(c, 17.4f32), vy(c, 15.4f32), d, d, 0.0f32, 90.0f32);
                (gp.AddPathLine).unwrap()(
                    fp,
                    vx(c, 19.4f32),
                    vy(c, 19.4f32),
                    vx(c, 4.6f32),
                    vy(c, 19.4f32),
                );
                (gp.AddPathArc).unwrap()(fp, vx(c, 2.6f32), vy(c, 15.4f32), d, d, 90.0f32, 90.0f32);
                (gp.ClosePathFigure).unwrap()(fp);
                (gp.FillPath).unwrap()((*c).g, br_tint, fp);
                (gp.DrawPath).unwrap()((*c).g, pen, fp);
                (gp.DeletePath).unwrap()(fp);
            }
            let mut gt: [f32; 6] = [7.8f32, 11.2f32, 10.6f32, 13.6f32, 7.8f32, 16.0f32];
            v_polyline(c, &raw mut gt as *mut f32, 3, pen_thin);
            v_line(c, 12.4f32, 16.0f32, 16.2f32, 16.0f32, pen_thin);
        }
        VICON_ARCHIVE => {
            // Polished format-colored archive package with crisp vertical zipper track!
            let lum: i32 = (col as usize & 255usize) as u8 as i32
                + ((col as u16 as i32 >> 8) as usize & 255usize) as u8 as i32
                + ((col >> 16) as usize & 255usize) as u8 as i32;
            let light_body: bool = lum > 640;
            let c_top: u32 = if light_body {
                (255 | 255 << 8) as u32 | 255u32 << 16
            } else {
                lighten_cref(col, 0.16f32)
            };
            let c_bot: u32 = if light_body {
                (226 | 232 << 8) as u32 | 240u32 << 16
            } else {
                darken_cref(col, 0.18f32)
            };
            let bg: *mut c_void = v_vgrad(
                c,
                3.0f32,
                21.0f32,
                cref_argb(c_top, 255u8),
                cref_argb(c_bot, 255u8),
            );
            if !bg.is_null() {
                v_rrect_fill(c, 3.4f32, 3.0f32, 17.2f32, 18.0f32, 3.2f32, bg);
                (gp.FreeBrush).unwrap()(bg);
            }
            // Subtle vertical zipper channel + alternating teeth + clasp
            let mut ch_br: *mut c_void = ptr::null_mut::<c_void>();
            let mut fg_br: *mut c_void = ptr::null_mut::<c_void>();
            (gp.CreateSolidFill).unwrap()(
                if light_body {
                    make_argb(48u8, 30u8, 41u8, 59u8)
                } else {
                    make_argb(60u8, 255u8, 255u8, 255u8)
                },
                &raw mut ch_br,
            );
            (gp.CreateSolidFill).unwrap()(
                if light_body {
                    make_argb(215u8, 51u8, 65u8, 85u8)
                } else {
                    make_argb(242u8, 255u8, 255u8, 255u8)
                },
                &raw mut fg_br,
            );
            if !ch_br.is_null() {
                v_rrect_fill(c, 10.4f32, 3.2f32, 3.2f32, 11.5f32, 0.8f32, ch_br);
                (gp.FreeBrush).unwrap()(ch_br);
            }
            if !fg_br.is_null() {
                v_rrect_fill(c, 9.6f32, 4.8f32, 2.3f32, 1.3f32, 0.5f32, fg_br);
                v_rrect_fill(c, 12.1f32, 7.0f32, 2.3f32, 1.3f32, 0.5f32, fg_br);
                v_rrect_fill(c, 9.6f32, 9.2f32, 2.3f32, 1.3f32, 0.5f32, fg_br);
                v_rrect_fill(c, 9.4f32, 12.2f32, 5.2f32, 5.4f32, 1.4f32, fg_br);
                (gp.FreeBrush).unwrap()(fg_br);
            }
            // Inner cutout on zipper clasp
            let mut cut_br: *mut c_void = ptr::null_mut::<c_void>();
            (gp.CreateSolidFill).unwrap()(cref_argb(c_bot, 255u8), &raw mut cut_br);
            if !cut_br.is_null() {
                v_rrect_fill(c, 10.8f32, 14.0f32, 2.4f32, 2.2f32, 0.7f32, cut_br);
                (gp.FreeBrush).unwrap()(cut_br);
            }
            // Crisp top edge highlight
            if !light_body {
                let hi: *mut c_void =
                    make_round_pen(make_argb(95u8, 255u8, 255u8, 255u8), vs(c, 0.95f32));
                if !hi.is_null() {
                    v_line(c, 5.6f32, 3.8f32, 18.4f32, 3.8f32, hi);
                    (gp.FreePen).unwrap()(hi);
                }
            }
        }
        VICON_FILE => {
            draw_doc_shell(c, br_tint, br_hi, pen_thin);
        }
        VICON_FILE_TEXT => {
            draw_doc_shell(c, br_tint, br_hi, pen_thin);
            v_line(c, 8.0f32, 11.6f32, 16.0f32, 11.6f32, pen_thin);
            v_line(c, 8.0f32, 14.8f32, 16.0f32, 14.8f32, pen_thin);
            v_line(c, 8.0f32, 18.0f32, 13.0f32, 18.0f32, pen_thin);
        }
        VICON_FILE_CODE => {
            draw_doc_shell(c, br_tint, br_hi, pen_thin);
            let mut lt: [f32; 6] = [10.5f32, 12.0f32, 7.9f32, 14.6f32, 10.5f32, 17.2f32];
            let mut gt: [f32; 6] = [13.5f32, 12.0f32, 16.1f32, 14.6f32, 13.5f32, 17.2f32];
            v_polyline(c, &raw mut lt as *mut f32, 3, pen_thin);
            v_polyline(c, &raw mut gt as *mut f32, 3, pen_thin);
        }
        VICON_FILE_IMAGE => {
            v_rrect_fill(c, 3.4f32, 4.4f32, 17.2f32, 15.2f32, 2.6f32, br_tint);
            v_rrect_stroke(c, 3.4f32, 4.4f32, 17.2f32, 15.2f32, 2.6f32, pen_thin);
            v_circle_fill(c, 8.4f32, 9.2f32, 1.6f32, br_solid);
            // Smooth mountain ridge
            let mut mp: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreatePath).unwrap()(GP_FILL_WINDING, &raw mut mp) == GP_OK && !mp.is_null() {
                let mut pts: [GpPointF; 5] = [
                    GpPointF {
                        x: vx(c, 4.2f32),
                        y: vy(c, 18.6f32),
                    },
                    GpPointF {
                        x: vx(c, 9.4f32),
                        y: vy(c, 13.0f32),
                    },
                    GpPointF {
                        x: vx(c, 12.4f32),
                        y: vy(c, 15.8f32),
                    },
                    GpPointF {
                        x: vx(c, 15.6f32),
                        y: vy(c, 11.4f32),
                    },
                    GpPointF {
                        x: vx(c, 19.8f32),
                        y: vy(c, 18.6f32),
                    },
                ];
                (gp.AddPathLine2).unwrap()(mp, &raw mut pts as *mut GpPointF, 5);
                (gp.ClosePathFigure).unwrap()(mp);
                (gp.FillPath).unwrap()((*c).g, br_hi, mp);
                (gp.DeletePath).unwrap()(mp);
            }
            let mut ridge: [f32; 8] = [
                5.4f32, 17.8f32, 9.4f32, 13.2f32, 12.4f32, 15.8f32, 15.6f32, 11.6f32,
            ];
            v_polyline(c, &raw mut ridge as *mut f32, 4, pen_thin);
            v_line(c, 15.6f32, 11.6f32, 19.2f32, 17.8f32, pen_thin);
        }
        VICON_FILE_AUDIO => {
            v_rrect_fill(c, 3.4f32, 4.4f32, 17.2f32, 15.2f32, 2.6f32, br_tint);
            v_rrect_stroke(c, 3.4f32, 4.4f32, 17.2f32, 15.2f32, 2.6f32, pen_thin);
            // Symmetrical waveform bars
            v_line(c, 7.2f32, 10.4f32, 7.2f32, 13.6f32, pen);
            v_line(c, 9.6f32, 8.4f32, 9.6f32, 15.6f32, pen);
            v_line(c, 12.0f32, 6.8f32, 12.0f32, 17.2f32, pen);
            v_line(c, 14.4f32, 9.0f32, 14.4f32, 15.0f32, pen);
            v_line(c, 16.8f32, 10.6f32, 16.8f32, 13.4f32, pen);
        }
        VICON_FILE_BIN => {
            // Sleek binary/executable app window
            v_rrect_fill(c, 3.4f32, 4.4f32, 17.2f32, 15.2f32, 2.4f32, br_tint);
            v_rrect_fill(c, 3.4f32, 4.4f32, 17.2f32, 4.2f32, 1.8f32, br_hi);
            v_rrect_stroke(c, 3.4f32, 4.4f32, 17.2f32, 15.2f32, 2.4f32, pen_thin);
            v_line(c, 3.8f32, 8.6f32, 20.2f32, 8.6f32, pen_thin);
            let mut prompt: [f32; 6] = [7.6f32, 11.8f32, 10.4f32, 14.0f32, 7.6f32, 16.2f32];
            v_polyline(c, &raw mut prompt as *mut f32, 3, pen_thin);
            v_line(c, 12.2f32, 16.2f32, 16.2f32, 16.2f32, pen_thin);
        }
        VICON_DRIVE => {
            // Sleek modern SSD/HDD drive enclosure with front bezel & LED
            v_rrect_fill(c, 2.8f32, 6.2f32, 18.4f32, 11.6f32, 2.6f32, br_tint);
            v_rrect_fill(c, 2.8f32, 12.4f32, 18.4f32, 5.4f32, 2.2f32, br_hi);
            v_rrect_stroke(c, 2.8f32, 6.2f32, 18.4f32, 11.6f32, 2.6f32, pen);
            v_line(c, 3.4f32, 12.4f32, 20.6f32, 12.4f32, pen_thin);
            v_line(c, 6.2f32, 15.1f32, 11.4f32, 15.1f32, pen_thin);
            v_circle_fill(c, 17.2f32, 15.1f32, 1.35f32, br_solid);
        }
        VICON_SEARCH => {
            v_circle_fill(c, 10.4f32, 10.4f32, 6.0f32, br_tint);
            v_circle_stroke(c, 10.4f32, 10.4f32, 6.0f32, pen);
            v_line(c, 15.0f32, 15.0f32, 20.2f32, 20.2f32, pen);
        }
        VICON_CHECK => {
            let mut chk: [f32; 6] = [5.2f32, 12.5f32, 10.0f32, 17.4f32, 19.0f32, 7.2f32];
            let cp: *mut c_void = make_round_pen(cref_argb(col, 255u8), vs(c, 2.5f32));
            if !cp.is_null() {
                v_polyline(c, &raw mut chk as *mut f32, 3, cp);
                (gp.FreePen).unwrap()(cp);
            }
        }
        VICON_CHECK_CIRCLE => {
            v_circle_fill(c, 12.0f32, 12.0f32, 9.6f32, br_solid);
            let wp: *mut c_void =
                make_round_pen(make_argb(255u8, 255u8, 255u8, 255u8), vs(c, 2.3f32));
            if !wp.is_null() {
                let mut chk: [f32; 6] = [7.6f32, 12.3f32, 10.6f32, 15.4f32, 16.8f32, 8.8f32];
                v_polyline(c, &raw mut chk as *mut f32, 3, wp);
                (gp.FreePen).unwrap()(wp);
            }
        }
        VICON_ERROR_CIRCLE => {
            v_circle_fill(c, 12.0f32, 12.0f32, 9.6f32, br_solid);
            let wp: *mut c_void =
                make_round_pen(make_argb(255u8, 255u8, 255u8, 255u8), vs(c, 2.3f32));
            if !wp.is_null() {
                v_line(c, 8.4f32, 8.4f32, 15.6f32, 15.6f32, wp);
                v_line(c, 15.6f32, 8.4f32, 8.4f32, 15.6f32, wp);
                (gp.FreePen).unwrap()(wp);
            }
        }
        VICON_CHEVRON_UP => {
            let mut ch: [f32; 6] = [6.5f32, 14.8f32, 12.0f32, 9.2f32, 17.5f32, 14.8f32];
            let cp: *mut c_void = make_round_pen(cref_argb(col, 255u8), vs(c, 2.3f32));
            if !cp.is_null() {
                v_polyline(c, &raw mut ch as *mut f32, 3, cp);
                (gp.FreePen).unwrap()(cp);
            }
        }
        VICON_CHEVRON_DOWN => {
            let mut ch: [f32; 6] = [6.5f32, 9.2f32, 12.0f32, 14.8f32, 17.5f32, 9.2f32];
            let cp: *mut c_void = make_round_pen(cref_argb(col, 255u8), vs(c, 2.3f32));
            if !cp.is_null() {
                v_polyline(c, &raw mut ch as *mut f32, 3, cp);
                (gp.FreePen).unwrap()(cp);
            }
        }
        VICON_KRAM_MARK => {
            // Mini polished KRAM brand emblem
            let mut p1: GpPointF = GpPointF {
                x: vx(c, 2.0f32),
                y: vy(c, 2.0f32),
            };
            let mut p2: GpPointF = GpPointF {
                x: vx(c, 22.0f32),
                y: vy(c, 22.0f32),
            };
            let mut bg: *mut c_void = ptr::null_mut::<c_void>();
            if (gp.CreateLineBrush).unwrap()(
                &raw mut p1,
                &raw mut p2,
                make_argb(255u8, 79u8, 70u8, 229u8),
                make_argb(255u8, 14u8, 165u8, 233u8),
                GP_WRAP_TILEFLIPXY,
                &raw mut bg,
            ) == GP_OK
                && !bg.is_null()
            {
                v_rrect_fill(c, 2.0f32, 2.0f32, 20.0f32, 20.0f32, 5.2f32, bg);
                (gp.FreeBrush).unwrap()(bg);
            }
            let wp: *mut c_void =
                make_round_pen(make_argb(255u8, 255u8, 255u8, 255u8), vs(c, 2.4f32));
            if !wp.is_null() {
                v_line(c, 8.2f32, 6.4f32, 8.2f32, 15.0f32, wp);
                v_line(c, 15.8f32, 6.6f32, 8.8f32, 11.4f32, wp);
                v_line(c, 11.2f32, 10.2f32, 16.0f32, 15.0f32, wp);
                (gp.FreePen).unwrap()(wp);
            }
            let mut cyan: *mut c_void = ptr::null_mut::<c_void>();
            (gp.CreateSolidFill).unwrap()(make_argb(240u8, 125u8, 211u8, 252u8), &raw mut cyan);
            if !cyan.is_null() {
                v_rrect_fill(c, 7.2f32, 17.5f32, 6.8f32, 1.9f32, 0.95f32, cyan);
                (gp.FreeBrush).unwrap()(cyan);
            }
        }
        _ => {}
    }
    if !pen.is_null() {
        (gp.FreePen).unwrap()(pen);
    }
    if !pen_thin.is_null() {
        (gp.FreePen).unwrap()(pen_thin);
    }
    if !br_solid.is_null() {
        (gp.FreeBrush).unwrap()(br_solid);
    }
    if !br_tint.is_null() {
        (gp.FreeBrush).unwrap()(br_tint);
    }
    if !br_hi.is_null() {
        (gp.FreeBrush).unwrap()(br_hi);
    }
}

// Premultiplied 32bpp ARGB Bitmap Creation + Fast AlphaBlend Cache
unsafe fn render_to_dib(bw: i32, bh: i32, draw: impl FnOnce(*mut c_void)) -> *mut HBITMAP__ {
    let mut bmi: tagBITMAPINFO = unsafe { core::mem::zeroed() };
    memset(&raw mut bmi as *mut c_void, 0, size_of::<tagBITMAPINFO>());
    bmi.bmiHeader.biSize = size_of::<tagBITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = bw;
    bmi.bmiHeader.biHeight = -bh;
    // top-down
    bmi.bmiHeader.biPlanes = 1u16;
    bmi.bmiHeader.biBitCount = 32u16;
    bmi.bmiHeader.biCompression = 0u32;
    let mut bits: *mut c_void = ptr::null_mut::<c_void>();
    let hbmp: *mut HBITMAP__ = CreateDIBSection(
        ptr::null_mut::<HDC__>(),
        &raw mut bmi,
        0u32,
        &raw mut bits,
        ptr::null_mut::<c_void>(),
        0u32,
    );
    if hbmp.is_null() || bits.is_null() {
        if !hbmp.is_null() {
            DeleteObject(hbmp.cast::<c_void>());
        }
        return ptr::null_mut::<HBITMAP__>();
    }
    memset(bits, 0, bw as usize * bh as usize * 4usize);
    let mut gpbmp: *mut c_void = ptr::null_mut::<c_void>();
    if (gp.CreateBitmapFromScan0).unwrap()(
        bw,
        bh,
        bw * 4,
        GP_PIXFMT_32BPP_PARGB,
        bits.cast::<u8>(),
        &raw mut gpbmp,
    ) == GP_OK
        && !gpbmp.is_null()
    {
        let mut g: *mut c_void = ptr::null_mut::<c_void>();
        if (gp.GetImageGraphicsContext).unwrap()(gpbmp, &raw mut g) == GP_OK && !g.is_null() {
            (gp.SetSmoothingMode).unwrap()(g, GP_SMOOTH_ANTIALIAS);
            (gp.SetPixelOffsetMode).unwrap()(g, GP_PIXELOFFSET_HQ);
            draw(g);
            (gp.DeleteGraphics).unwrap()(g);
        }
        (gp.DisposeImage).unwrap()(gpbmp);
    }
    hbmp
}

unsafe fn render_icon_to_dib(icon_id: i32, sz: i32, pad: i32, col: u32) -> *mut HBITMAP__ {
    if !gp.ready || sz <= 0 {
        return ptr::null_mut::<HBITMAP__>();
    }
    render_to_dib(sz + pad * 2, sz + pad * 2, |g| {
        render_icon_gdip(g, pad as f32, pad as f32, sz as f32, icon_id, col)
    })
}

pub(crate) unsafe fn gui_icon_create_menu_bitmap(
    icon_id: i32,
    mut sz: i32,
    col: u32,
) -> *mut HBITMAP__ {
    if sz < 12 {
        sz = 16;
    }
    render_icon_to_dib(icon_id, sz, 0, col)
}

pub(crate) unsafe fn gui_draw_vector_icon(
    hdc: *mut HDC__,
    cx: i32,
    cy: i32,
    sz: i32,
    icon_id: i32,
    col: u32,
) {
    if hdc.is_null() || sz <= 0 {
        return;
    }
    if !gp.ready {
        // Safe fallback if gdiplus.dll somehow failed to load
        let br: *mut HBRUSH__ = CreateSolidBrush(col);
        let mut rc: tagRECT = tagRECT {
            left: cx - sz / 3,
            top: cy - sz / 3,
            right: cx + sz / 3,
            bottom: cy + sz / 3,
        };
        FillRect(hdc, &raw mut rc, br);
        DeleteObject(br.cast::<c_void>());
        return;
    }
    // Look up in premultiplied ARGB bitmap cache
    let mut hit: *mut IconCacheEntry = ptr::null_mut::<IconCacheEntry>();
    {
        let mut i: i32 = 0;
        'cycle1: while i < s_cache_count {
            if (*(&raw mut s_cache as *mut IconCacheEntry).wrapping_offset(i as isize)).icon_id
                == icon_id
                && (*(&raw mut s_cache as *mut IconCacheEntry).wrapping_offset(i as isize)).sz == sz
                && (*(&raw mut s_cache as *mut IconCacheEntry).wrapping_offset(i as isize)).col
                    == col
                && (*(&raw mut s_cache as *mut IconCacheEntry).wrapping_offset(i as isize)).is_dark
                    as i32
                    == g_theme.is_dark as i32
            {
                hit = (&raw mut s_cache as *mut IconCacheEntry).wrapping_offset(i as isize);
                break 'cycle1;
            }
            i += 1;
        }
    }
    if hit.is_null() {
        if s_cache_count >= 192 {
            gui_icons_clear_cache();
        }
        let pad: i32 = 2;
        let hbmp: *mut HBITMAP__ = render_icon_to_dib(icon_id, sz, pad, col);
        if hbmp.is_null() {
            return;
        }
        hit = (&raw mut s_cache as *mut IconCacheEntry).wrapping_offset(
            ({
                let before = s_cache_count;
                s_cache_count += 1;
                before
            }) as isize,
        );
        (*hit).icon_id = icon_id;
        (*hit).sz = sz;
        (*hit).col = col;
        (*hit).is_dark = g_theme.is_dark;
        (*hit).hbmp = hbmp;
        (*hit).bw = sz + pad * 2;
        (*hit).bh = sz + pad * 2;
    }
    let dx: i32 = cx - (*hit).bw / 2;
    let dy: i32 = cy - (*hit).bh / 2;
    blend_picture(hdc, dx, dy, (*hit).bw, (*hit).bh, (*hit).hbmp, 0);
}

pub(crate) unsafe fn gui_draw_spinner(
    hdc: *mut HDC__,
    cx: i32,
    cy: i32,
    sz: i32,
    angle_deg: f32,
    col: u32,
) {
    if !gp.ready || hdc.is_null() || sz <= 0 {
        return;
    }
    let mut g: *mut c_void = ptr::null_mut::<c_void>();
    if (gp.CreateFromHDC).unwrap()(hdc, &raw mut g) != GP_OK || g.is_null() {
        return;
    }
    (gp.SetSmoothingMode).unwrap()(g, GP_SMOOTH_ANTIALIAS);
    (gp.SetPixelOffsetMode).unwrap()(g, GP_PIXELOFFSET_HQ);
    let r: f32 = sz as f32 * 0.42f32;
    let mut w: f32 = sz as f32 * 0.12f32;
    if w < 2.0f32 {
        w = 2.0f32;
    }
    let track: *mut c_void = make_round_pen(
        cref_argb(col, (if g_theme.is_dark { 55 } else { 42 }) as u8),
        w,
    );
    let arc: *mut c_void = make_round_pen(cref_argb(col, 255u8), w);
    if !track.is_null() {
        (gp.DrawEllipse).unwrap()(
            g,
            track,
            cx as f32 - r,
            cy as f32 - r,
            r * 2.0f32,
            r * 2.0f32,
        );
        (gp.FreePen).unwrap()(track);
    }
    if !arc.is_null() {
        (gp.DrawArc).unwrap()(
            g,
            arc,
            cx as f32 - r,
            cy as f32 - r,
            r * 2.0f32,
            r * 2.0f32,
            angle_deg,
            110.0f32,
        );
        (gp.FreePen).unwrap()(arc);
    }
    (gp.DeleteGraphics).unwrap()(g);
}

// Smart File-Type & Archive Format Icon/Color Classifier
pub(crate) unsafe fn gui_color_for_archive(name: *mut i8) -> u32 {
    let e: *mut i8 = kram_get_ext(name);
    if _stricmp(e, cstr!("kram")) == 0 || _stricmp(e, cstr!("krm")) == 0 {
        return g_theme.badge_krm;
    }
    if _stricmp(e, cstr!("zip")) == 0 {
        return g_theme.badge_zip;
    }
    if _stricmp(e, cstr!("rar")) == 0 {
        return g_theme.badge_rar;
    }
    if _stricmp(e, cstr!("arj")) == 0 {
        return g_theme.badge_arj;
    }
    g_theme.badge_krm
}

unsafe fn ext_in_list(ext: *mut i8, list: *mut *mut i8) -> bool {
    {
        let mut i: i32 = 0;
        while !(*list.wrapping_offset(i as isize)).is_null() {
            if _stricmp(ext, *list.wrapping_offset(i as isize)) == 0 {
                return true;
            }
            i += 1;
        }
    }
    false
}

pub(crate) unsafe fn gui_icon_for_filename(name: *mut i8, out_col: *mut u32) -> i32 {
    let ext: *mut i8 = kram_get_ext(name);
    static mut code_exts: [*mut i8; 44] = [
        cstr!("c"),
        cstr!("h"),
        cstr!("cpp"),
        cstr!("cc"),
        cstr!("cxx"),
        cstr!("hpp"),
        cstr!("hh"),
        cstr!("py"),
        cstr!("rs"),
        cstr!("go"),
        cstr!("java"),
        cstr!("js"),
        cstr!("mjs"),
        cstr!("cjs"),
        cstr!("ts"),
        cstr!("tsx"),
        cstr!("jsx"),
        cstr!("cs"),
        cstr!("swift"),
        cstr!("kt"),
        cstr!("rb"),
        cstr!("php"),
        cstr!("html"),
        cstr!("htm"),
        cstr!("css"),
        cstr!("scss"),
        cstr!("xml"),
        cstr!("svg"),
        cstr!("json"),
        cstr!("ndjson"),
        cstr!("yaml"),
        cstr!("yml"),
        cstr!("toml"),
        cstr!("sql"),
        cstr!("sh"),
        cstr!("bash"),
        cstr!("bat"),
        cstr!("cmd"),
        cstr!("ps1"),
        cstr!("rc"),
        cstr!("def"),
        cstr!("manifest"),
        cstr!("cmake"),
        ptr::null_mut::<i8>(),
    ];
    static mut img_exts: [*mut i8; 13] = [
        cstr!("png"),
        cstr!("jpg"),
        cstr!("jpeg"),
        cstr!("bmp"),
        cstr!("gif"),
        cstr!("ico"),
        cstr!("webp"),
        cstr!("tif"),
        cstr!("tiff"),
        cstr!("tga"),
        cstr!("psd"),
        cstr!("avif"),
        ptr::null_mut::<i8>(),
    ];
    static mut audio_exts: [*mut i8; 15] = [
        cstr!("wav"),
        cstr!("mp3"),
        cstr!("flac"),
        cstr!("ogg"),
        cstr!("opus"),
        cstr!("aac"),
        cstr!("m4a"),
        cstr!("wma"),
        cstr!("mp4"),
        cstr!("mkv"),
        cstr!("avi"),
        cstr!("mov"),
        cstr!("webm"),
        cstr!("wmv"),
        ptr::null_mut::<i8>(),
    ];
    static mut text_exts: [*mut i8; 20] = [
        cstr!("txt"),
        cstr!("md"),
        cstr!("markdown"),
        cstr!("log"),
        cstr!("csv"),
        cstr!("tsv"),
        cstr!("pdf"),
        cstr!("doc"),
        cstr!("docx"),
        cstr!("xls"),
        cstr!("xlsx"),
        cstr!("ppt"),
        cstr!("pptx"),
        cstr!("rtf"),
        cstr!("ini"),
        cstr!("cfg"),
        cstr!("conf"),
        cstr!("env"),
        cstr!("gitignore"),
        ptr::null_mut::<i8>(),
    ];
    static mut bin_exts: [*mut i8; 21] = [
        cstr!("exe"),
        cstr!("dll"),
        cstr!("lib"),
        cstr!("obj"),
        cstr!("res"),
        cstr!("sys"),
        cstr!("so"),
        cstr!("dylib"),
        cstr!("o"),
        cstr!("a"),
        cstr!("bin"),
        cstr!("dat"),
        cstr!("pdb"),
        cstr!("exp"),
        cstr!("ilk"),
        cstr!("safetensors"),
        cstr!("gguf"),
        cstr!("onnx"),
        cstr!("msi"),
        cstr!("msix"),
        ptr::null_mut::<i8>(),
    ];
    if !ext.is_null() && *ext != 0 {
        if ext_in_list(ext, &raw mut code_exts as *mut *mut i8) {
            if !out_col.is_null() {
                *out_col = g_theme.info;
            }
            return VICON_FILE_CODE;
        }
        if ext_in_list(ext, &raw mut img_exts as *mut *mut i8) {
            if !out_col.is_null() {
                *out_col = g_theme.success;
            }
            return VICON_FILE_IMAGE;
        }
        if ext_in_list(ext, &raw mut audio_exts as *mut *mut i8) {
            if !out_col.is_null() {
                *out_col = g_theme.badge_rar;
            }
            return VICON_FILE_AUDIO;
        }
        if ext_in_list(ext, &raw mut text_exts as *mut *mut i8) {
            if !out_col.is_null() {
                *out_col = if g_theme.is_dark {
                    (148 | 178 << 8) as u32 | 224u32 << 16
                } else {
                    (59 | 108 << 8) as u32 | 184u32 << 16
                };
            }
            return VICON_FILE_TEXT;
        }
        if ext_in_list(ext, &raw mut bin_exts as *mut *mut i8) {
            if !out_col.is_null() {
                *out_col = g_theme.badge_arj;
            }
            return VICON_FILE_BIN;
        }
    }
    if !out_col.is_null() {
        *out_col = g_theme.text_secondary;
    }
    VICON_FILE
}

#[cfg(test)]
pub(crate) mod picture_tests {
    use super::*;
    // The theme and the kept pictures belong to the whole program, but tests run side by side.
    pub(crate) fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
        static DRAWING: std::sync::Mutex<()> = std::sync::Mutex::new(());
        // After a failed test the others can still go on.
        DRAWING.lock().unwrap_or_else(|failed| failed.into_inner())
    }

    // The pixels of a one-colored picture after drawing on it.
    pub(crate) unsafe fn drawn(
        w: i32,
        h: i32,
        blank: u32,
        draw: impl FnOnce(*mut HDC__),
    ) -> Vec<u32> {
        let mut info: tagBITMAPINFO = core::mem::zeroed();
        info.bmiHeader.biSize = size_of::<tagBITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits: *mut c_void = ptr::null_mut();
        let dc = CreateCompatibleDC(ptr::null_mut());
        let bmp = CreateDIBSection(dc, &raw mut info, 0, &raw mut bits, ptr::null_mut(), 0);
        assert!(!bits.is_null());
        let old = SelectObject(dc, bmp.cast());
        let pixels = core::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize);
        pixels.fill(blank);
        draw(dc);
        // Also waits until everything is drawn.
        SelectObject(dc, old);
        let out = pixels.iter().map(|p| p & 0x00FF_FFFF).collect();
        DeleteObject(bmp.cast());
        DeleteDC(dc);
        out
    }

    #[test]
    fn a_kept_box_looks_like_a_drawn_one() {
        let _one = one_at_a_time();
        unsafe {
            gui_icons_init();
            assert!(gp.ready);
            let (fill, border, none) = (0x00AA_5522, 0x0022_DDEE, u32::MAX);
            for (w, h) in [(1, 1), (3, 6), (5, 6), (48, 8), (23, 23), (66, 48), (301, 28)] {
                for rad in [0, 2, 3, 6, 11, 40] {
                    for (fill, border) in [(fill, none), (fill, border), (none, border)] {
                        let mut rc = tagRECT {
                            left: 7,
                            top: 5,
                            right: 7 + w,
                            bottom: 5 + h,
                        };
                        let size = (w + 14, h + 10);
                        let direct = drawn(size.0, size.1, 0x0030_4050, |dc| {
                            let mut g: *mut c_void = ptr::null_mut();
                            assert_eq!((gp.CreateFromHDC).unwrap()(dc, &raw mut g), GP_OK);
                            (gp.SetSmoothingMode).unwrap()(g, GP_SMOOTH_ANTIALIAS);
                            (gp.SetPixelOffsetMode).unwrap()(g, GP_PIXELOFFSET_HQ);
                            let (x, y, w, h) = (7.0, 5.0, w as f32, h as f32);
                            draw_box(g, x, y, w, h, rad as f32, fill, border);
                            (gp.DeleteGraphics).unwrap()(g);
                        });
                        let kept = drawn(size.0, size.1, 0x0030_4050, |dc| {
                            assert!(gui_gdip_fill_round_rect(
                                dc,
                                &raw mut rc,
                                rad as f32,
                                fill,
                                border
                            ));
                        });
                        // Blending rounds each color by itself, so allow the smallest step.
                        for (a, b) in direct.iter().zip(&kept) {
                            for shift in [0, 8, 16] {
                                let step = (a >> shift & 255).abs_diff(b >> shift & 255);
                                assert!(step <= 1, "{w}x{h} radius {rad}: {a:06x} and {b:06x}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn kept_pictures_stay_within_their_limits() {
        let _one = one_at_a_time();
        unsafe {
            gui_icons_init();
            gui_icons_clear_cache();
            let often = kept_picture([9; 6], 8, 8, |_| ());
            let mut all = vec![often];
            for (count, side) in [(1000, 8), (200, 200), (3, 2000)] {
                for i in 0..count {
                    let pic = kept_picture([side as u32, i, 0, 0, 0, 0], side, side, |_| ());
                    assert_eq!(pic.is_null(), side == 2000, "too large to keep");
                    all.push(pic);
                    assert!(s_kept_count <= 256 && s_kept_bytes <= KEPT_BYTES);
                    // The one in constant use is never the one to go.
                    assert_eq!(kept_picture([9; 6], 8, 8, |_| panic!()), often);
                }
            }
            let mut about: tagBITMAP = core::mem::zeroed();
            let mut check = || {
                for &pic in &all {
                    // Windows only describes pictures that still exist.
                    let size = size_of::<tagBITMAP>() as i32;
                    let exists = GetObjectW(pic.cast(), size, (&raw mut about).cast()) != 0;
                    let kept = (0..s_kept_count).any(|i| s_kept[i].hbmp == pic);
                    assert_eq!(exists, kept, "a picture exists as long as it is kept");
                }
            };
            check();
            gui_icons_clear_cache();
            assert_eq!((s_kept_count, s_kept_bytes), (0, 0));
            check();
        }
    }
}
