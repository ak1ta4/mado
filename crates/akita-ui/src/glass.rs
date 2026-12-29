//! Authentic Windows 11 frosted glass compositor engine (`Windows.UI.Composition` + WARP Direct2D)
//! with **native GPU compositor spring animations** (`SpringScalarNaturalMotionAnimation` + `ExpressionAnimation`).
//!
//! Because geometry (`x, y, w, h, r`) and `Opacity` are driven by `Windows.UI.Composition`
//! expressions and GPU springs, opening/closing panels animates at the monitor's native
//! refresh rate (144Hz/240Hz) with **0% CPU** and **zero `SetWindowRgn` churn**.

use std::time::Duration;

use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Foundation::{IPropertyValue, IReference, PropertyValue, Size, TimeSpan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
};
use windows::UI::Color as UiColor;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBrush, CompositionDrawingSurface, CompositionEffectSourceParameter,
    CompositionGraphicsDevice, CompositionNineGridBrush, CompositionPropertySet,
    CompositionRoundedRectangleGeometry, CompositionStretch, CompositionSurfaceBrush, Compositor,
    ContainerVisual, ExpressionAnimation,
};
use windows::Win32::Foundation::{E_INVALIDARG, HMODULE, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_COMPOSITE_MODE_SOURCE_OVER,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1Saturation, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device,
    ID2D1DeviceContext, ID2D1Factory1,
};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::{
    ICompositionDrawingSurfaceInterop, ICompositorDesktopInterop, ICompositorInterop,
};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl,
};
use windows_core::{GUID, HSTRING, Interface, PCWSTR, Result as WinResult, h, implement};

use crate::layout::UiRect;
use crate::renderer::UiError;

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct SaturationEffect {
    amount: f32,
    source: IGraphicsEffectSource,
}

impl SaturationEffect {
    fn new(source: IGraphicsEffectSource, amount: f32) -> IGraphicsEffect {
        Self { amount, source }.into()
    }
}

impl IGraphicsEffect_Impl for SaturationEffect_Impl {
    fn Name(&self) -> WinResult<HSTRING> {
        Ok(HSTRING::new())
    }
    fn SetName(&self, _: &HSTRING) -> WinResult<()> {
        Ok(())
    }
}

impl IGraphicsEffectSource_Impl for SaturationEffect_Impl {}

impl IGraphicsEffectD2D1Interop_Impl for SaturationEffect_Impl {
    fn GetEffectId(&self) -> WinResult<GUID> {
        Ok(CLSID_D2D1Saturation)
    }
    fn GetNamedPropertyMapping(
        &self,
        _: &PCWSTR,
        _: *mut u32,
        _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> WinResult<()> {
        Err(E_INVALIDARG.into())
    }
    fn GetPropertyCount(&self) -> WinResult<u32> {
        Ok(1)
    }
    fn GetProperty(&self, index: u32) -> WinResult<IPropertyValue> {
        if index == 0 {
            PropertyValue::CreateSingle(self.amount)?.cast()
        } else {
            Err(E_INVALIDARG.into())
        }
    }
    fn GetSource(&self, index: u32) -> WinResult<IGraphicsEffectSource> {
        if index == 0 {
            Ok(self.source.clone())
        } else {
            Err(E_INVALIDARG.into())
        }
    }
    fn GetSourceCount(&self) -> WinResult<u32> {
        Ok(1)
    }
}

/// Shared `Windows.UI.Composition` + WARP Direct2D frosted glass engine bound to `show_hwnd`.
pub struct GlassEngine {
    pub compositor: Compositor,
    pub d2d_factory: ID2D1Factory1,
    _d3d: ID3D11Device,
    _d2d_device: ID2D1Device,
    pub graphics: CompositionGraphicsDevice,
    _target: DesktopWindowTarget,
    pub root: ContainerVisual,
    backdrop_brush: CompositionBrush,
    tint_brush: CompositionBrush,
    rim_brush: CompositionBrush,
    shadow_brush: CompositionNineGridBrush,
    shadow_reach: f32,
    overlay_size: Vector2,
}

impl GlassEngine {
    /// Creates a `Windows.UI.Composition` visual host on `show_hwnd` with Gruvbox frosted glass.
    pub fn new(show_hwnd: HWND, width: u32, height: u32, dpi_scale: f32) -> Result<Self, UiError> {
        if width == 0 || height == 0 {
            return Err(UiError::InvalidDimensions { width, height });
        }
        let s = dpi_scale.max(1.0);
        let compositor = Compositor::new()?;
        let d2d_factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };

        let mut d3d_opt = None;
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&raw mut d3d_opt),
                None,
                None,
            )?;
        }
        let d3d = d3d_opt.ok_or(UiError::InvalidDimensions { width: 0, height: 0 })?;
        let dxgi: IDXGIDevice = d3d.cast()?;
        let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi)? };
        let graphics = unsafe {
            compositor
                .cast::<ICompositorInterop>()?
                .CreateGraphicsDevice(&d2d_device)?
        };

        let target = unsafe {
            compositor
                .cast::<ICompositorDesktopInterop>()?
                .CreateDesktopWindowTarget(show_hwnd, true)?
        };
        let overlay_size = Vector2 {
            X: width as f32,
            Y: height as f32,
        };
        let root = compositor.CreateContainerVisual()?;
        root.SetSize(overlay_size)?;
        target.SetRoot(&root)?;

        // Live HostBackdropBrush + Saturation(1.45) for crisp translucent Gruvbox glass
        let backdrop_brush: CompositionBrush = match compositor.CreateHostBackdropBrush() {
            Ok(host_brush) => {
                let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                let fx = SaturationEffect::new(src.cast()?, 1.45);
                if let Ok(factory) = compositor.CreateEffectFactory(&fx)
                    && let Ok(eff_brush) = factory.CreateBrush()
                    && eff_brush.SetSourceParameter(h!("behind"), &host_brush).is_ok()
                {
                    eff_brush.cast()?
                } else {
                    host_brush.cast()?
                }
            }
            Err(_) => compositor
                .CreateColorBrushWithColor(ui_rgba(0x28, 0x28, 0x28, 232))?
                .cast()?,
        };

        // Authentic Gruvbox Material dark charcoal glass (#282828 -> #1d2021) — distinct from pure black!
        let tint_grad = compositor.CreateLinearGradientBrush()?;
        tint_grad.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        tint_grad.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        tint_grad.ColorStops()?.Append(
            &compositor.CreateColorGradientStopWithOffsetAndColor(0.0, ui_rgba(0x28, 0x28, 0x28, 206))?,
        )?;
        tint_grad.ColorStops()?.Append(
            &compositor.CreateColorGradientStopWithOffsetAndColor(1.0, ui_rgba(0x1d, 0x20, 0x21, 224))?,
        )?;
        let tint_brush: CompositionBrush = tint_grad.cast()?;

        // Warm Gruvbox cream specular glass rim (#ebdbb2)
        let rim_grad = compositor.CreateLinearGradientBrush()?;
        rim_grad.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        rim_grad.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        rim_grad.ColorStops()?.Append(
            &compositor.CreateColorGradientStopWithOffsetAndColor(0.0, ui_rgba(0xeb, 0xdb, 0xb2, 62))?,
        )?;
        rim_grad.ColorStops()?.Append(
            &compositor.CreateColorGradientStopWithOffsetAndColor(1.0, ui_rgba(0xeb, 0xdb, 0xb2, 18))?,
        )?;
        let rim_brush: CompositionBrush = rim_grad.cast()?;

        let shadow_reach = (26.0 * s).round();
        let shadow_brush = build_shadow_brush(&compositor, &graphics, shadow_reach, (20.0 * s).round())?;

        Ok(Self {
            compositor,
            d2d_factory,
            _d3d: d3d,
            _d2d_device: d2d_device,
            graphics,
            _target: target,
            root,
            backdrop_brush,
            tint_brush,
            rim_brush,
            shadow_brush,
            shadow_reach,
            overlay_size,
        })
    }

    /// Creates a floating frosted-glass card whose geometry (`px, py, w, h, r`) is bound via GPU expressions.
    pub fn create_card(&self) -> Result<GlassCard, UiError> {
        let c = &self.compositor;
        let props = c.CreatePropertySet()?;
        for name in [h!("px"), h!("py"), h!("w"), h!("h"), h!("r")] {
            props.InsertScalar(name, 0.0)?;
        }

        let expr = |e: &HSTRING| -> Result<ExpressionAnimation, UiError> {
            let x = c.CreateExpressionAnimationWithExpression(e)?;
            x.SetReferenceParameter(h!("g"), &props)?;
            Ok(x)
        };

        let pos2 = expr(h!("Vector2(g.px, g.py)"))?;
        let pos3 = expr(h!("Vector3(g.px, g.py, 0)"))?;
        let size = expr(h!("Vector2(Max(g.w, 1), Max(g.h, 1))"))?;
        let radius = expr(h!("Vector2(Min(g.r, g.h * 0.5), Min(g.r, g.h * 0.5))"))?;

        let root = c.CreateContainerVisual()?;
        root.SetIsVisible(false)?;

        let sr = self.shadow_reach;
        let shadow = c.CreateSpriteVisual()?;
        shadow.SetBrush(&self.shadow_brush)?;
        shadow.StartAnimation(
            h!("Offset"),
            &expr(&HSTRING::from(format!(
                "Vector3(g.px - {sr}, g.py - {sr} + {}, 0)",
                (sr * 0.22).round()
            )))?,
        )?;
        shadow.StartAnimation(
            h!("Size"),
            &expr(&HSTRING::from(format!(
                "Vector2(Max(g.w, 1) + {}, Max(g.h, 1) + {})",
                sr * 2.0,
                sr * 2.0
            )))?,
        )?;

        let clip_geo: CompositionRoundedRectangleGeometry = c.CreateRoundedRectangleGeometry()?;
        clip_geo.StartAnimation(h!("Offset"), &pos2)?;
        clip_geo.StartAnimation(h!("Size"), &size)?;
        clip_geo.StartAnimation(h!("CornerRadius"), &radius)?;

        let body = c.CreateContainerVisual()?;
        body.SetSize(self.overlay_size)?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&clip_geo)?)?;

        let backdrop = c.CreateSpriteVisual()?;
        backdrop.SetBrush(&self.backdrop_brush)?;
        backdrop.StartAnimation(h!("Offset"), &pos3)?;
        backdrop.StartAnimation(h!("Size"), &size)?;

        let tint = c.CreateSpriteVisual()?;
        tint.SetBrush(&self.tint_brush)?;
        tint.StartAnimation(h!("Offset"), &pos3)?;
        tint.StartAnimation(h!("Size"), &size)?;

        let content_brush = c.CreateSurfaceBrush()?;
        content_brush.SetStretch(CompositionStretch::None)?;
        let content = c.CreateSpriteVisual()?;
        content.SetBrush(&content_brush)?;
        content.StartAnimation(h!("Offset"), &pos3)?;
        content.StartAnimation(h!("Size"), &size)?;

        let body_kids = body.Children()?;
        body_kids.InsertAtTop(&backdrop)?;
        body_kids.InsertAtTop(&tint)?;
        body_kids.InsertAtTop(&content)?;

        let rim_geo = c.CreateRoundedRectangleGeometry()?;
        rim_geo.StartAnimation(h!("Offset"), &expr(h!("Vector2(g.px + 0.5, g.py + 0.5)"))?)?;
        rim_geo.StartAnimation(h!("Size"), &expr(h!("Vector2(Max(g.w - 1, 0), Max(g.h - 1, 0))"))?)?;
        rim_geo.StartAnimation(
            h!("CornerRadius"),
            &expr(h!("Vector2(Max(Min(g.r, g.h * 0.5) - 0.5, 0), Max(Min(g.r, g.h * 0.5) - 0.5, 0))"))?,
        )?;
        let rim_shape = c.CreateSpriteShapeWithGeometry(&rim_geo)?;
        rim_shape.SetStrokeThickness(1.0)?;
        rim_shape.SetStrokeBrush(&self.rim_brush)?;
        let rim = c.CreateShapeVisual()?;
        rim.SetSize(self.overlay_size)?;
        rim.Shapes()?.Append(&rim_shape)?;

        let kids = root.Children()?;
        kids.InsertAtTop(&shadow)?;
        kids.InsertAtTop(&body)?;
        kids.InsertAtTop(&rim)?;

        self.root.Children()?.InsertAtTop(&root)?;

        Ok(GlassCard {
            compositor: c.clone(),
            root,
            props,
            content_brush,
            surface: None,
            surface_size: (0, 0),
            visible: false,
        })
    }
}

/// A single floating frosted-glass island or panel with GPU-driven spring animations.
pub struct GlassCard {
    compositor: Compositor,
    root: ContainerVisual,
    props: CompositionPropertySet,
    content_brush: CompositionSurfaceBrush,
    surface: Option<CompositionDrawingSurface>,
    surface_size: (u32, u32),
    visible: bool,
}

impl GlassCard {
    pub fn set_visible(&mut self, visible: bool) {
        if self.visible != visible {
            self.visible = visible;
            let _ = self.root.SetIsVisible(visible);
        }
    }

    /// Immediately places the glass card at `rect` with `radius` and full opacity (for top bar islands).
    pub fn set_rect(&mut self, rect: UiRect, radius: f32) -> Result<(), UiError> {
        let w = rect.w.max(1.0);
        let h = rect.h.max(1.0);
        let r = radius.min(h * 0.5).min(w * 0.5);
        for (name, val) in [
            (h!("px"), rect.x),
            (h!("py"), rect.y),
            (h!("w"), w),
            (h!("h"), h),
            (h!("r"), r),
        ] {
            self.props.StopAnimation(name)?;
            self.props.InsertScalar(name, val)?;
        }
        self.root.StopAnimation(h!("Opacity"))?;
        self.root.SetOpacity(1.0)?;
        self.set_visible(true);
        Ok(())
    }

    /// Launches a buttery-smooth **native GPU 144Hz spring animation** expanding into `target`.
    pub fn animate_open(&mut self, target: UiRect, radius: f32) -> Result<(), UiError> {
        let w = target.w.max(1.0);
        let h = target.h.max(1.0);
        let r = radius.min(h * 0.5).min(w * 0.5);

        // Snap X, W, R immediately; spring Y and H + fade Opacity smoothly on the GPU compositor!
        self.props.StopAnimation(h!("px"))?;
        self.props.InsertScalar(h!("px"), target.x)?;
        self.props.StopAnimation(h!("w"))?;
        self.props.InsertScalar(h!("w"), w)?;
        self.props.StopAnimation(h!("r"))?;
        self.props.InsertScalar(h!("r"), r)?;

        self.start_spring(h!("py"), target.y - 12.0, target.y, 0.78, 46)?;
        self.start_spring(h!("h"), (h * 0.72).max(24.0), h, 0.76, 48)?;

        self.animate_opacity(0.0, 1.0, 150)?;
        self.set_visible(true);
        Ok(())
    }

    /// Smoothly updates a currently open panel's target rect via GPU spring (zero jump!).
    pub fn animate_to(&mut self, target: UiRect, radius: f32) -> Result<(), UiError> {
        let w = target.w.max(1.0);
        let h = target.h.max(1.0);
        let r = radius.min(h * 0.5).min(w * 0.5);
        self.start_spring_from_current(h!("px"), target.x, 0.82, 44)?;
        self.start_spring_from_current(h!("py"), target.y, 0.82, 44)?;
        self.start_spring_from_current(h!("w"), w, 0.82, 44)?;
        self.start_spring_from_current(h!("h"), h, 0.82, 44)?;
        self.props.InsertScalar(h!("r"), r)?;
        Ok(())
    }

    /// Launches a fast GPU compositor spring + fade-out when closing a panel.
    pub fn animate_close(&mut self, from: UiRect) -> Result<(), UiError> {
        self.start_spring_from_current(h!("py"), from.y - 10.0, 0.90, 36)?;
        self.start_spring_from_current(h!("h"), (from.h * 0.78).max(20.0), 0.90, 36)?;
        self.animate_opacity(1.0, 0.0, 110)?;
        Ok(())
    }

    fn start_spring(
        &self,
        prop: &HSTRING,
        initial: f32,
        target: f32,
        damping: f32,
        period_ms: u64,
    ) -> Result<(), UiError> {
        let spring = self.compositor.CreateSpringScalarAnimation()?;
        spring.SetInitialValue(&single(initial)?)?;
        spring.SetFinalValue(&single(target)?)?;
        spring.SetDampingRatio(damping)?;
        spring.SetPeriod(span(Duration::from_millis(period_ms)))?;
        self.props.StartAnimation(prop, &spring)?;
        Ok(())
    }

    fn start_spring_from_current(
        &self,
        prop: &HSTRING,
        target: f32,
        damping: f32,
        period_ms: u64,
    ) -> Result<(), UiError> {
        let spring = self.compositor.CreateSpringScalarAnimation()?;
        spring.SetFinalValue(&single(target)?)?;
        spring.SetDampingRatio(damping)?;
        spring.SetPeriod(span(Duration::from_millis(period_ms)))?;
        self.props.StartAnimation(prop, &spring)?;
        Ok(())
    }

    fn animate_opacity(&self, from: f32, to: f32, ms: u64) -> Result<(), UiError> {
        let kf = self.compositor.CreateScalarKeyFrameAnimation()?;
        kf.InsertKeyFrame(0.0, from)?;
        kf.InsertKeyFrame(1.0, to)?;
        kf.SetDuration(span(Duration::from_millis(ms)))?;
        self.root.StartAnimation(h!("Opacity"), &kf)?;
        Ok(())
    }

    /// Paints the card's Direct2D content surface (in card-local physical pixel coordinates `0..w, 0..h`).
    pub fn paint(
        &mut self,
        engine: &GlassEngine,
        width: u32,
        height: u32,
        draw: impl FnOnce(&ID2D1DeviceContext),
    ) -> Result<(), UiError> {
        let w = width.max(1);
        let h = height.max(1);
        if self.surface.is_none() || self.surface_size != (w, h) {
            let surf = engine.graphics.CreateDrawingSurface(
                Size {
                    Width: w as f32,
                    Height: h as f32,
                },
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                DirectXAlphaMode::Premultiplied,
            )?;
            self.content_brush.SetSurface(&surf)?;
            self.surface = Some(surf);
            self.surface_size = (w, h);
        }

        let Some(surf) = &self.surface else {
            return Ok(());
        };
        let interop: ICompositionDrawingSurfaceInterop = surf.cast()?;
        let mut offset = POINT::default();
        let dc: ID2D1DeviceContext = unsafe { interop.BeginDraw(None::<*const RECT>, &raw mut offset)? };
        unsafe {
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            dc.SetTransform(&Matrix3x2 {
                M11: 1.0,
                M12: 0.0,
                M21: 0.0,
                M22: 1.0,
                M31: offset.x as f32,
                M32: offset.y as f32,
            });
            dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        }
        draw(&dc);
        unsafe { interop.EndDraw()?; }
        Ok(())
    }
}

fn single(v: f32) -> Result<IReference<f32>, UiError> {
    Ok(PropertyValue::CreateSingle(v)?.cast()?)
}

fn span(d: Duration) -> TimeSpan {
    TimeSpan {
        Duration: (d.as_nanos() / 100) as i64,
    }
}

fn build_shadow_brush(
    c: &Compositor,
    graphics: &CompositionGraphicsDevice,
    reach: f32,
    corner: f32,
) -> Result<CompositionNineGridBrush, UiError> {
    let inset = reach + corner;
    let n = (inset * 2.0) as u32 + 2;
    let half = n as f32 * 0.5;
    let edge = half - reach;
    let mut px = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let ax = (x as f32 + 0.5 - half).abs();
            let ay = (y as f32 + 0.5 - half).abs();
            let qx = ax - edge + corner;
            let qy = ay - edge + corner;
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner;
            let soft = (1.0 - (d / reach + 0.12).clamp(0.0, 1.0)).powi(3) * 0.54;
            let tight = (1.0 - (d / (reach * 0.24)).clamp(0.0, 1.0)).powi(2) * 0.30;
            let a = (soft + tight).clamp(0.0, 1.0);
            px.extend_from_slice(&[0, 0, 0, (a * 255.0).round() as u8]);
        }
    }

    let surf = graphics.CreateDrawingSurface(
        Size { Width: n as f32, Height: n as f32 },
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        DirectXAlphaMode::Premultiplied,
    )?;
    let interop: ICompositionDrawingSurfaceInterop = surf.cast()?;
    let mut offset = POINT::default();
    let dc: ID2D1DeviceContext = unsafe { interop.BeginDraw(None::<*const RECT>, &raw mut offset)? };
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        colorContext: std::mem::ManuallyDrop::new(None),
    };
    let bmp: ID2D1Bitmap1 = unsafe {
        dc.CreateBitmap(
            windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U { width: n, height: n },
            Some(px.as_ptr().cast()),
            n * 4,
            &raw const props,
        )?
    };
    unsafe {
        dc.SetTransform(&Matrix3x2 {
            M11: 1.0,
            M12: 0.0,
            M21: 0.0,
            M22: 1.0,
            M31: offset.x as f32,
            M32: offset.y as f32,
        });
        dc.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        dc.DrawImage(&bmp, None, None, D2D1_INTERPOLATION_MODE_LINEAR, D2D1_COMPOSITE_MODE_SOURCE_OVER);
        interop.EndDraw()?;
    }

    let surf_brush = c.CreateSurfaceBrushWithSurface(&surf)?;
    surf_brush.SetStretch(CompositionStretch::Fill)?;
    let nine = c.CreateNineGridBrush()?;
    nine.SetInsets(inset)?;
    nine.SetSource(&surf_brush)?;
    Ok(nine)
}

fn ui_rgba(r: u8, g: u8, b: u8, a: u8) -> UiColor {
    UiColor { A: a, R: r, G: g, B: b }
}
