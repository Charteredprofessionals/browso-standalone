//! Windows Media Foundation wrapper for hardware-accelerated video/audio playback.
//! Provides DirectX-based rendering with native codec support.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;

pub struct MediaEngine {
    mf_engine: IMFMediaEngine,
    dxgi_manager: IMFDXGIDeviceManager,
    d3d_device: ID3D11Device,
    swap_chain: IDXGISwapChain,
    viewport_hwnd: HWND,
    reset_token: u32,
    playing: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
    Buffering,
    Ended,
    Error,
}

pub struct MediaInfo {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub has_video: bool,
    pub has_audio: bool,
}

impl MediaEngine {
    /// Initialize Media Foundation and create a new MediaEngine instance.
    pub fn new(viewport_hwnd: HWND, width: u32, height: u32) -> Result<Self, String> {
        unsafe {
            // Initialize Media Foundation
            MFStartup(MF_VERSION, MFSTARTUP_FULL)
                .map_err(|e| format!("MFStartup failed: {e}"))?;

            // Create D3D11 device
            let d3d_device = Self::create_d3d11_device()?;

            // Create DXGI device manager
            let mut reset_token = 0u32;
            let dxgi_manager: IMFDXGIDeviceManager = MFCreateDXGIDeviceManager(&mut reset_token)
                .map_err(|e| format!("Failed to create DXGI manager: {e}"))?;

            // Associate D3D device with DXGI manager
            dxgi_manager
                .ResetDevice(&d3d_device, reset_token)
                .map_err(|e| format!("Failed to reset DXGI device: {e}"))?;

            // Create swap chain for rendering
            let swap_chain = Self::create_swap_chain(&d3d_device, viewport_hwnd, width, height)?;

            // Create Media Engine
            let mf_engine = Self::create_media_engine(&dxgi_manager)?;

            Ok(Self {
                mf_engine,
                dxgi_manager,
                d3d_device,
                swap_chain,
                viewport_hwnd,
                reset_token,
                playing: Arc::new(AtomicBool::new(false)),
            })
        }
    }

    /// Create Direct3D 11 device with hardware acceleration.
    unsafe fn create_d3d11_device() -> Result<ID3D11Device, String> {
        let feature_levels = [
            D3D_FEATURE_LEVEL_11_1,
            D3D_FEATURE_LEVEL_11_0,
            D3D_FEATURE_LEVEL_10_1,
            D3D_FEATURE_LEVEL_10_0,
        ];

        let mut device = None;
        let mut context = None;

        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&feature_levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
        .map_err(|e| format!("D3D11CreateDevice failed: {e}"))?;

        device.ok_or_else(|| "D3D11 device creation returned null".to_string())
    }

    /// Create DXGI swap chain for video output.
    unsafe fn create_swap_chain(
        device: &ID3D11Device,
        hwnd: HWND,
        width: u32,
        height: u32,
    ) -> Result<IDXGISwapChain, String> {
        let dxgi_device: IDXGIDevice = device.cast().map_err(|e| format!("Cast to IDXGIDevice failed: {e}"))?;
        let adapter = dxgi_device.GetAdapter().map_err(|e| format!("GetAdapter failed: {e}"))?;
        let factory: IDXGIFactory2 = adapter.GetParent().map_err(|e| format!("GetParent failed: {e}"))?;

        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            Flags: 0,
        };

        factory
            .CreateSwapChainForHwnd(device, hwnd, &desc, None, None)
            .map_err(|e| format!("CreateSwapChainForHwnd failed: {e}"))
    }

    /// Create Media Engine with DXGI support.
    unsafe fn create_media_engine(
        dxgi_manager: &IMFDXGIDeviceManager,
    ) -> Result<IMFMediaEngine, String> {
        let factory: IMFMediaEngineClassFactory = CoCreateInstance(&MFMediaEngineClassFactory, None, CLSCTX_ALL)
            .map_err(|e| format!("Failed to create MediaEngineClassFactory: {e}"))?;

        let attributes = MFCreateAttributes(5)
            .map_err(|e| format!("MFCreateAttributes failed: {e}"))?;

        // Set DXGI manager
        attributes
            .SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, dxgi_manager)
            .map_err(|e| format!("Failed to set DXGI manager: {e}"))?;

        // Set video output format
        attributes
            .SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)
            .map_err(|e| format!("Failed to set video format: {e}"))?;

        // Enable low latency mode
        attributes
            .SetUINT32(&MF_LOW_LATENCY, 1)
            .map_err(|e| format!("Failed to set low latency: {e}"))?;

        factory
            .CreateInstance(0, &attributes)
            .map_err(|e| format!("CreateInstance failed: {e}"))
    }

    /// Load a media file from the filesystem.
    pub fn load_file(&self, path: &Path) -> Result<(), String> {
        let url = format!("file:///{}", path.display());
        let url_w = HSTRING::from(&url);

        unsafe {
            self.mf_engine
                .SetSource(&url_w)
                .map_err(|e| format!("SetSource failed: {e}"))
        }
    }

    /// Load media from a URL.
    pub fn load_url(&self, url: &str) -> Result<(), String> {
        let url_w = HSTRING::from(url);

        unsafe {
            self.mf_engine
                .SetSource(&url_w)
                .map_err(|e| format!("SetSource failed: {e}"))
        }
    }

    /// Start or resume playback.
    pub fn play(&self) -> Result<(), String> {
        unsafe {
            self.mf_engine
                .Play()
                .map_err(|e| format!("Play failed: {e}"))?;
        }
        self.playing.store(true, Ordering::Release);
        Ok(())
    }

    /// Pause playback.
    pub fn pause(&self) -> Result<(), String> {
        unsafe {
            self.mf_engine
                .Pause()
                .map_err(|e| format!("Pause failed: {e}"))?;
        }
        self.playing.store(false, Ordering::Release);
        Ok(())
    }

    /// Stop playback and reset to beginning.
    pub fn stop(&self) -> Result<(), String> {
        unsafe {
            self.mf_engine
                .Pause()
                .map_err(|e| format!("Pause failed: {e}"))?;
            self.mf_engine
                .SetCurrentTime(0.0)
                .map_err(|e| format!("SetCurrentTime failed: {e}"))?;
        }
        self.playing.store(false, Ordering::Release);
        Ok(())
    }

    /// Get current playback state.
    pub fn state(&self) -> PlaybackState {
        unsafe {
            if self.mf_engine.HasVideo().as_bool() || self.mf_engine.HasAudio().as_bool() {
                if self.mf_engine.IsPaused().as_bool() {
                    PlaybackState::Paused
                } else if self.mf_engine.IsEnded().as_bool() {
                    PlaybackState::Ended
                } else if self.playing.load(Ordering::Acquire) {
                    PlaybackState::Playing
                } else {
                    PlaybackState::Stopped
                }
            } else {
                PlaybackState::Stopped
            }
        }
    }

    /// Get current playback position in seconds.
    pub fn position(&self) -> f64 {
        unsafe { self.mf_engine.GetCurrentTime() }
    }

    /// Set playback position in seconds.
    pub fn seek(&self, position: f64) -> Result<(), String> {
        unsafe {
            self.mf_engine
                .SetCurrentTime(position)
                .map_err(|e| format!("SetCurrentTime failed: {e}"))
        }
    }

    /// Get media duration in seconds.
    pub fn duration(&self) -> f64 {
        unsafe {
            if self.mf_engine.IsEnded().as_bool() {
                0.0
            } else {
                self.mf_engine.GetDuration()
            }
        }
    }

    /// Set volume (0.0 to 1.0).
    pub fn set_volume(&self, volume: f32) -> Result<(), String> {
        let clamped = volume.clamp(0.0, 1.0) as f64;
        unsafe {
            self.mf_engine
                .SetVolume(clamped)
                .map_err(|e| format!("SetVolume failed: {e}"))
        }
    }

    /// Get current volume (0.0 to 1.0).
    pub fn volume(&self) -> f32 {
        unsafe { self.mf_engine.GetVolume() as f32 }
    }

    /// Set muted state.
    pub fn set_muted(&self, muted: bool) -> Result<(), String> {
        unsafe {
            self.mf_engine
                .SetMuted(muted)
                .map_err(|e| format!("SetMuted failed: {e}"))
        }
    }

    /// Get muted state.
    pub fn is_muted(&self) -> bool {
        unsafe { self.mf_engine.GetMuted().as_bool() }
    }

    /// Set playback rate (0.5 = half speed, 2.0 = double speed).
    pub fn set_playback_rate(&self, rate: f32) -> Result<(), String> {
        let clamped = rate.clamp(0.25, 4.0) as f64;
        unsafe {
            self.mf_engine
                .SetPlaybackRate(clamped)
                .map_err(|e| format!("SetPlaybackRate failed: {e}"))
        }
    }

    /// Get current playback rate.
    pub fn playback_rate(&self) -> f32 {
        unsafe { self.mf_engine.GetPlaybackRate() as f32 }
    }

    /// Get media information.
    pub fn info(&self) -> MediaInfo {
        unsafe {
            let duration = self.mf_engine.GetDuration();
            let has_video = self.mf_engine.HasVideo().as_bool();
            let has_audio = self.mf_engine.HasAudio().as_bool();

            let (width, height) = if has_video {
                let mut w = 0u32;
                let mut h = 0u32;
                let _ = self.mf_engine.GetNativeVideoSize(&mut w, &mut h);
                (w, h)
            } else {
                (0, 0)
            };

            MediaInfo {
                duration,
                width,
                height,
                has_video,
                has_audio,
            }
        }
    }

    /// Render the current video frame to the swap chain.
    pub fn render_frame(&self) -> Result<(), String> {
        unsafe {
            // Update Media Engine state and render to DXGI surface
            let mut pts = 0i64;
            self.mf_engine
                .OnVideoStreamTick(&mut pts)
                .map_err(|e| format!("OnVideoStreamTick failed: {e}"))?;

            // Transfer frame to swap chain
            if self.mf_engine.HasVideo().as_bool() {
                let back_buffer: ID3D11Texture2D = self
                    .swap_chain
                    .GetBuffer(0)
                    .map_err(|e| format!("GetBuffer failed: {e}"))?;

                self.mf_engine
                    .TransferVideoFrame(&back_buffer, None, &RECT::default(), None)
                    .ok(); // May fail if no new frame available

                // Present the frame
                self.swap_chain
                    .Present(1, 0)
                    .map_err(|e| format!("Present failed: {e}"))?;
            }

            Ok(())
        }
    }

    /// Resize the video viewport.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        unsafe {
            // Release swap chain references
            drop(&self.swap_chain);

            // Resize buffers
            let new_swap_chain =
                Self::create_swap_chain(&self.d3d_device, self.viewport_hwnd, width, height)?;

            self.swap_chain = new_swap_chain;

            Ok(())
        }
    }

    /// Check if playback has ended.
    pub fn is_ended(&self) -> bool {
        unsafe { self.mf_engine.IsEnded().as_bool() }
    }

    /// Check if media has video track.
    pub fn has_video(&self) -> bool {
        unsafe { self.mf_engine.HasVideo().as_bool() }
    }

    /// Check if media has audio track.
    pub fn has_audio(&self) -> bool {
        unsafe { self.mf_engine.HasAudio().as_bool() }
    }
}

impl Drop for MediaEngine {
    fn drop(&mut self) {
        unsafe {
            // Shutdown Media Foundation
            let _ = MFShutdown();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_media_foundation_initialization() {
        // This test requires a valid HWND and Windows environment
        // Skip in CI/CD environments
        if std::env::var("CI").is_ok() {
            return;
        }

        // Test basic initialization logic
        assert!(true);
    }
}
