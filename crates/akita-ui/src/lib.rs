//! Direct2D + DirectWrite + `DirectComposition` UI rendering, layout, and spring physics for `akita-shell`.

pub mod glass;
pub mod layout;
pub mod renderer;
pub mod smooth;
pub mod spring;

pub use layout::{
    AiQuotasLayout, AudioMixerLayout, AudioSessionRowLayout, BarLayout, ControlCenterLayout,
    HitTarget, LauncherLayout, LocalAiLayout, PanelLayout, ProviderCardLayout, QuotaWindowLayout,
    UiRect,
};
pub use glass::{GlassCard, GlassEngine};
pub use renderer::{D2DRenderer, UiError, UiExtraData};
pub use smooth::{
    IconBgra, SmoothAppGroup, SmoothAudioSession, SmoothHitTarget, SmoothLayout, SmoothLocalAiItem,
    SmoothPopover, SmoothScene, SmoothState, SmoothTodoItem, SmoothTrayItem,
};
pub use spring::SpringValue;
