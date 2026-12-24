//! Frames drawn in part into a real window on OpenGL, presented as the app presents them: a frame
//! that changed nothing leaves the picture the next ones draw parts of as it was. (A test that draws
//! into a texture never presents it: wgpu blacked out a window's picture no pass had touched, and
//! only a tablet showed it.) Needs an X server (`xvfb-run`) and OpenGL; skipped without.
#![cfg(target_os = "linux")]
#![allow(unsafe_code, clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Mutex, MutexGuard, PoisonError};

use procraft_engine::document::Document;
use procraft_engine::geom::{Affine, IRect, Vec2};
use procraft_engine::mesh::read_obj;
use procraft_engine::stroke::Stamp;
use procraft_gpu::{Canvas, Gpu, MeshView, Orbit, StrokeStyle, StrokeTool, Target, read_texture, wgpu};
use wgpu::rwh;
use x11_dl::xlib;

const SIZE: (u32, u32) = (320, 240);

/// A window of [`SIZE`] on the display `DISPLAY` names.
struct XWindow {
    x: xlib::Xlib,
    display: *mut xlib::Display,
    window: xlib::Window,
}

impl Drop for XWindow {
    fn drop(&mut self) {
        // SAFETY: the window is open; its display stays so, as the instance made on it may
        unsafe {
            (self.x.XUnmapWindow)(self.display, self.window);
            (self.x.XSync)(self.display, 0);
        }
    }
}

impl XWindow {
    fn open() -> Option<XWindow> {
        let x = xlib::Xlib::open().ok()?;
        // SAFETY: Xlib's own calls, on the display just opened, from this thread alone
        unsafe {
            (x.XInitThreads)();
            let display = (x.XOpenDisplay)(std::ptr::null());
            if display.is_null() {
                return None;
            }
            let root = (x.XDefaultRootWindow)(display);
            let window = (x.XCreateSimpleWindow)(display, root, 0, 0, SIZE.0, SIZE.1, 0, 0, 0);
            (x.XMapWindow)(display, window);
            (x.XSync)(display, 0);
            Some(XWindow { x, display, window })
        }
    }

    fn surface(&self, instance: &wgpu::Instance) -> wgpu::Surface<'static> {
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(self.raw_display()),
            raw_window_handle: rwh::XlibWindowHandle::new(self.window).into(),
        };
        // SAFETY: the window stays open to the test's end
        unsafe { instance.create_surface_unsafe(target) }.unwrap()
    }

    fn raw_display(&self) -> rwh::RawDisplayHandle {
        rwh::XlibDisplayHandle::new(NonNull::new(self.display.cast::<c_void>()), 0).into()
    }

    /// What the window shows (RGB).
    fn shows(&self) -> Vec<[u8; 3]> {
        // SAFETY: the window is open, mapped and of this size; the image is let go once read
        unsafe {
            (self.x.XSync)(self.display, 0);
            let image = (self.x.XGetImage)(self.display, self.window, 0, 0, SIZE.0, SIZE.1, !0, xlib::ZPixmap);
            let px = (0..SIZE.0 * SIZE.1)
                .map(|i| {
                    let p = (self.x.XGetPixel)(image, (i % SIZE.0) as i32, (i / SIZE.0) as i32);
                    [(p >> 16) as u8, (p >> 8) as u8, p as u8]
                })
                .collect();
            (self.x.XDestroyImage)(image);
            px
        }
    }
}

#[derive(Debug)]
struct Display(rwh::RawDisplayHandle);
// SAFETY: Xlib is told of threads as the display is opened
unsafe impl Send for Display {}
// SAFETY: as above
unsafe impl Sync for Display {}
impl rwh::HasDisplayHandle for Display {
    fn display_handle(&self) -> Result<rwh::DisplayHandle<'_>, rwh::HandleError> {
        // SAFETY: the display stays open to the test's end
        Ok(unsafe { rwh::DisplayHandle::borrow_raw(self.0) })
    }
}

/// The window, its surface on OpenGL set up as the app's is, and its format.
struct Shown {
    /// (one window at a time: one over another hides what it shows)
    _alone: MutexGuard<'static, ()>,
    window: XWindow,
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    format: wgpu::TextureFormat,
}

impl Shown {
    fn new() -> Option<Shown> {
        static ALONE: Mutex<()> = Mutex::new(());
        let alone = ALONE.lock().unwrap_or_else(PoisonError::into_inner);
        let window = XWindow::open()?;
        let mut desc = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(Display(window.raw_display())));
        desc.backends = wgpu::Backends::GL;
        let instance = wgpu::Instance::new(desc);
        let surface = window.surface(&instance);
        let gpu = Gpu::for_surface(instance, &surface).ok()?;
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = *caps.formats.iter().find(|f| !f.is_srgb())?;
        let mut config = surface.get_default_config(&gpu.adapter, SIZE.0, SIZE.1)?;
        config.format = format;
        surface.configure(&gpu.device, &config);
        Some(Shown { _alone: alone, window, gpu, surface, format })
    }

    /// A frame drawn by `draw`, which tells where it differs from the last if only in part.
    fn frame(&self, draw: impl FnOnce(&wgpu::TextureView) -> Option<IRect>) {
        let image = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            _ => panic!("no image of the window"),
        };
        let view = image.texture.create_view(&wgpu::TextureViewDescriptor::default());
        if let Some(p) = draw(&view) {
            procraft_gpu::window_changed(&self.surface, [p.x0, p.y0, p.x1, p.y1]);
        }
        self.gpu.queue.present(image);
    }

    /// What `draw` draws whole into a texture (RGB).
    fn whole(&self, draw: impl FnOnce(&wgpu::TextureView)) -> Vec<[u8; 3]> {
        let texture = self.gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("whole"),
            size: wgpu::Extent3d { width: SIZE.0, height: SIZE.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        draw(&texture.create_view(&wgpu::TextureViewDescriptor::default()));
        let px = read_texture(&self.gpu, &texture, SIZE.0, SIZE.1).unwrap();
        let bgra = self.format == wgpu::TextureFormat::Bgra8Unorm;
        px.as_chunks::<4>().0.iter().map(|&[r, g, b, _]| if bgra { [b, g, r] } else { [r, g, b] }).collect()
    }
}

/// How many pixels differ by more than rounding.
fn differing(a: &[[u8; 3]], b: &[[u8; 3]]) -> usize {
    a.iter().zip(b).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 1)).count()
}

fn target(view: &wgpu::TextureView, format: wgpu::TextureFormat) -> Target<'_> {
    Target {
        view,
        format,
        size: SIZE,
        to_screen: Affine { a: 0.75, b: 0.0, c: 0.0, d: 0.75, e: 20.0, f: 15.0 },
        surround: [0.2, 0.3, 0.4],
        grid: None,
        selection: None,
        backdrop: None,
        convert: None,
        lut: None,
        crisp_from: f32::INFINITY,
        look: None,
        traced: true,
    }
}

#[test]
fn a_frame_that_changed_nothing_leaves_the_window_as_it_was() {
    let Some(shown) = Shown::new() else { return eprintln!("skipped: no X server or OpenGL") };
    let gpu = &shown.gpu;
    let mut doc = Document::new(360, 280);
    let layer = doc.current();
    let mut canvas = Canvas::new(gpu, &doc).unwrap();
    let mut kept = false;
    let mut in_part = 0;
    let mut show = |canvas: &mut Canvas, doc: &mut Document, what: &str| {
        shown.frame(|view| {
            canvas.window_next(kept);
            canvas.render(gpu, doc, Some(target(view, shown.format)));
            in_part += usize::from(canvas.window_changed().is_some());
            canvas.window_changed()
        });
        kept = true;
        let whole = shown.whole(|view| {
            canvas.render(gpu, doc, Some(target(view, shown.format)));
        });
        let seen = shown.window.shows();
        assert_eq!(differing(&seen, &whole), 0, "{what}: pixels of the window that are wrong");
    };
    show(&mut canvas, &mut doc, "the first frame");
    canvas.begin_stroke(layer, StrokeStyle::new(StrokeTool::Paint, [0.9, 0.2, 0.1], 1.0));
    for k in 0..6u8 {
        let at = Vec2::new(40.0 + 50.0 * f32::from(k), 60.0 + 30.0 * f32::from(k % 3));
        canvas.add_stamps(&[Stamp::round(at, 12.0, 1.0)]);
        show(&mut canvas, &mut doc, "a dab");
        // still for longer than the window has images, now and then
        for _ in 0..k {
            show(&mut canvas, &mut doc, "a frame with nothing new");
        }
    }
    canvas.end_stroke();
    show(&mut canvas, &mut doc, "the lift");
    show(&mut canvas, &mut doc, "a frame after the lift");
    canvas.undo();
    show(&mut canvas, &mut doc, "an undo");
    show(&mut canvas, &mut doc, "a frame after the undo");
    assert!(in_part > 15, "{in_part} frames in part: they weren't what was looked at");
    assert_eq!(gpu.errors(), 0);
}

const SQUARE: &str = "v -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvn 0 0 1\n\
usemtl a\nf 1/1/1 2/2/1 3/3/1 4/4/1\n";

#[test]
fn a_model_s_frame_that_changed_nothing_leaves_the_window_as_it_was() {
    let Some(shown) = Shown::new() else { return eprintln!("skipped: no X server or OpenGL") };
    let gpu = &shown.gpu;
    let mesh = read_obj(SQUARE, None).unwrap();
    let mut view = MeshView::new(gpu, &mesh, 4, shown.format);
    view.show_environment(gpu, false);
    let show = |view: &mut MeshView, part: Option<IRect>, what: &str| {
        let lay = |view: &mut MeshView, target: &wgpu::TextureView, part| {
            let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            view.keep(gpu, &mut encoder, SIZE.0, SIZE.1, [0.2, 0.3, 0.4, 1.0], None);
            view.lay_kept(gpu, &mut encoder, target, part);
            gpu.queue.submit([encoder.finish()]);
        };
        shown.frame(|target| {
            lay(view, target, part);
            part
        });
        let whole = shown.whole(|target| lay(view, target, None));
        assert_eq!(differing(&shown.window.shows(), &whole), 0, "{what}: pixels of the window that are wrong");
    };
    view.set_base(gpu, 0, [0.8, 0.2, 0.1]);
    view.orbit = Orbit { target: [0.0; 3], rotation: Orbit::rotation_of(0.0, 0.0), distance: 3.0, fov: 0.9 };
    show(&mut view, None, "the first frame");
    for _ in 0..4 {
        show(&mut view, Some(IRect::EMPTY), "a still frame");
        show(&mut view, Some(IRect::new(100, 80, 160, 120)), "a frame in part");
    }
    view.orbit.rotation = Orbit::rotation_of(0.4, 0.2);
    show(&mut view, None, "a turn");
    show(&mut view, Some(IRect::EMPTY), "a still frame after the turn");
    show(&mut view, Some(IRect::new(0, 0, 320, 200)), "most of the window");
    assert_eq!(gpu.errors(), 0);
}
