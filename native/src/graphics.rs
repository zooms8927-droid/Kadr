use super::*;
use windows::{
    core::Interface,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};
#[derive(Default)]
pub struct Canvas {
    target: Option<ID2D1HwndRenderTarget>,
    failed: Option<Instant>,
    pub from: ui::Buffer,
    pub to: ui::Buffer,
    pub mix: ui::Buffer,
    pub cached: Option<(Instant, i32, i32)>,
}
impl Canvas {
    pub fn initialized(&self) -> bool {
        self.target.is_some()
    }
    pub unsafe fn paint(&mut self, hwnd: HWND, r: RECT, render: impl FnOnce(HDC)) -> bool {
        if self.failed.is_some_and(|t| t.elapsed().as_secs() < 30) {
            return false;
        }
        let result = (|| -> windows::core::Result<()> {
            let size = D2D_SIZE_U {
                width: r.right as u32,
                height: r.bottom as u32,
            };
            if self.target.is_none() {
                let factory: ID2D1Factory =
                    D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
                let props = D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_HARDWARE,
                    usage: D2D1_RENDER_TARGET_USAGE_GDI_COMPATIBLE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    ..Default::default()
                };
                self.target = Some(factory.CreateHwndRenderTarget(
                    &props,
                    &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                        hwnd,
                        pixelSize: size,
                        presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY,
                    },
                )?);
            }
            let target = self.target.as_ref().unwrap();
            if target.GetPixelSize() != size {
                target.Resize(&size)?;
            }
            let interop: ID2D1GdiInteropRenderTarget = target.cast()?;
            target.BeginDraw();
            let result = (|| -> windows::core::Result<()> {
                let dc = interop.GetDC(D2D1_DC_INITIALIZE_MODE_CLEAR)?;
                let saved = SaveDC(dc);
                render(dc);
                let _ = RestoreDC(dc, saved);
                interop.ReleaseDC(None)
            })();
            target.EndDraw(None, None)?;
            result
        })();
        if result.is_err() {
            self.failed = Some(Instant::now());
            self.target = None;
            return false;
        }
        true
    }
    pub fn clear(&mut self) {
        self.from = Default::default();
        self.to = Default::default();
        self.mix = Default::default();
        self.cached = None;
    }
}
impl App {
    pub unsafe fn stage_frame(&mut self, dc: HDC, r: RECT) {
        let d = &mut self.d.ctrl;
        if let (Some(t), Some((cue, img))) = (d.fade, d.prior.as_ref()) {
            let elapsed = t.elapsed().as_millis();
            let duration = d.fade_ms() as u128;
            if elapsed < duration && r.right > 0 && r.bottom > 0 {
                let g = &mut d.graphics;
                let id = (t, r.right, r.bottom);
                if g.cached != Some(id) {
                    if let (Some(from), Some(to)) = (
                        ui::Buffer::new(dc, r.right, r.bottom),
                        ui::Buffer::new(dc, r.right, r.bottom),
                    ) {
                        ui::frame(from.dc, r, Some(cue), img.as_deref(), true);
                        ui::frame(to.dc, r, self.live.as_deref(), self.on_air.as_deref(), true);
                        g.from = from;
                        g.to = to;
                        g.cached = Some(id);
                    }
                }
                if g.cached == Some(id) {
                    g.mix.draw(dc, r, |out| {
                        let _ = BitBlt(out, 0, 0, r.right, r.bottom, g.from.dc, 0, 0, SRCCOPY);
                        let _ = AlphaBlend(
                            out,
                            0,
                            0,
                            r.right,
                            r.bottom,
                            g.to.dc,
                            0,
                            0,
                            r.right,
                            r.bottom,
                            BLENDFUNCTION {
                                BlendOp: 0,
                                BlendFlags: 0,
                                SourceConstantAlpha: (elapsed * 255 / duration) as u8,
                                AlphaFormat: 0,
                            },
                        );
                    });
                    return;
                }
            }
        }
        ui::frame(dc, r, self.live.as_deref(), self.on_air.as_deref(), true)
    }
    pub unsafe fn stop_fade(&mut self) {
        self.d.ctrl.fade = None;
        self.d.ctrl.prior = None;
        self.d.ctrl.graphics.clear();
        let _ = KillTimer(self.main, 4);
    }
    pub unsafe fn animate(&mut self) {
        let d = &mut self.d.ctrl;
        if d.fade
            .is_some_and(|t| t.elapsed().as_millis() >= d.fade_ms() as u128)
        {
            self.stop_fade();
        }
        repaint(self.stage);
    }
    pub unsafe fn scroll_frame(&mut self) {
        let d = &mut self.d.ctrl;
        let step = |v: i32| {
            if v == 0 {
                0
            } else {
                v.signum() * ((v.abs() + 3) / 4).max(1)
            }
        };
        let dy = step(d.scroll);
        self.d.scroll = (self.d.scroll + dy).clamp(0, self.d.max_scroll);
        d.scroll -= dy;
        if d.step != 0 {
            let amount = step(d.step);
            d.step -= amount;
            d.offset += amount;
            let rows = self.rows_for_view();
            let cap = rows.len().saturating_sub(self.rows);
            let d = &mut self.d.ctrl;
            let row = d.view.row();
            let height = |i: usize| {
                if matches!(rows.get(i), Some(desk::Row::Group(_))) {
                    40
                } else {
                    row
                }
            };
            while d.offset < 0 && self.top > 0 {
                self.top -= 1;
                d.offset += height(self.top);
            }
            while d.offset >= height(self.top) && self.top < cap {
                d.offset -= height(self.top);
                self.top += 1;
            }
            if self.top == 0 && d.offset < 0 || self.top >= cap && d.offset > 0 {
                d.offset = 0;
                d.step = 0;
            }
        }
        if self.d.ctrl.scroll == 0 && self.d.ctrl.step == 0 {
            let _ = KillTimer(self.main, 3);
        }
        self.panel_surfaces();
        repaint(self.main)
    }
}
