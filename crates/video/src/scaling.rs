//! Video scaling modes matching Wallpaper Engine's aspect-ratio options (`fill`,
//! `fit`, `stretch`, `center`) plus pure viewport math for unit testing.

/// How a video frame is fitted inside a monitor's physical pixel viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoScaleMode {
    /// Fill the entire monitor while preserving aspect ratio (crops overflow, WE default).
    #[default]
    Fill,
    /// Fit the entire video inside the monitor while preserving aspect ratio (letterbox/pillarbox).
    Fit,
    /// Stretch video to exact monitor dimensions (ignores aspect ratio).
    Stretch,
    /// Render at native 1:1 pixel dimensions centered on the monitor (no scaling).
    Center,
}

impl VideoScaleMode {
    /// Parses CLI / `project.json` scaling mode strings case-insensitively.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fill" | "cover" => Some(Self::Fill),
            "fit" | "contain" => Some(Self::Fit),
            "stretch" => Some(Self::Stretch),
            "center" | "unscaled" => Some(Self::Center),
            _ => None,
        }
    }

    /// Returns the native `libmpv` property pairs (`keepaspect`, `panscan`, `video-unscaled`)
    /// that achieve this scaling mode directly inside mpv's single GPU presentation pass.
    #[must_use]
    pub const fn mpv_properties(self) -> MpvScalingOptions {
        match self {
            Self::Fill => MpvScalingOptions {
                keepaspect: "yes",
                panscan: "1.0",
                video_unscaled: "no",
            },
            Self::Fit => MpvScalingOptions {
                keepaspect: "yes",
                panscan: "0.0",
                video_unscaled: "no",
            },
            Self::Stretch => MpvScalingOptions {
                keepaspect: "no",
                panscan: "0.0",
                video_unscaled: "no",
            },
            Self::Center => MpvScalingOptions {
                keepaspect: "yes",
                panscan: "0.0",
                video_unscaled: "yes",
            },
        }
    }

    /// Computes the destination `(x, y, width, height)` in monitor pixels for a video
    /// of size `(video_w, video_h)` inside `(viewport_w, viewport_h)`.
    #[must_use]
    pub fn compute_dest_rect(
        self,
        video_w: u32,
        video_h: u32,
        viewport_w: u32,
        viewport_h: u32,
    ) -> (i32, i32, u32, u32) {
        if video_w == 0 || video_h == 0 || viewport_w == 0 || viewport_h == 0 {
            return (0, 0, viewport_w, viewport_h);
        }

        let vw = f64::from(video_w);
        let vh = f64::from(video_h);
        let dw = f64::from(viewport_w);
        let dh = f64::from(viewport_h);

        let (out_w, out_h) = match self {
            Self::Stretch => (dw, dh),
            Self::Center => (vw, vh),
            Self::Fit => {
                let scale = (dw / vw).min(dh / vh);
                (vw * scale, vh * scale)
            }
            Self::Fill => {
                let scale = (dw / vw).max(dh / vh);
                (vw * scale, vh * scale)
            }
        };

        let rw = out_w.round().max(1.0) as u32;
        let rh = out_h.round().max(1.0) as u32;
        let x = ((dw - f64::from(rw)) * 0.5).round() as i32;
        let y = ((dh - f64::from(rh)) * 0.5).round() as i32;
        (x, y, rw, rh)
    }
}

/// Native `libmpv` scaling properties applied with zero extra render passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MpvScalingOptions {
    /// `keepaspect` (`"yes"` or `"no"`).
    pub keepaspect: &'static str,
    /// `panscan` (`"0.0"` or `"1.0"`).
    pub panscan: &'static str,
    /// `video-unscaled` (`"yes"` or `"no"`).
    pub video_unscaled: &'static str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ultrawide_scaling_modes_match_expected_geometry() {
        // 16:9 video (1920x1080) on 21:9 ultrawide monitor (3440x1440)
        assert_eq!(
            VideoScaleMode::Fill.compute_dest_rect(1920, 1080, 3440, 1440),
            (0, -248, 3440, 1935)
        );
        assert_eq!(
            VideoScaleMode::Fit.compute_dest_rect(1920, 1080, 3440, 1440),
            (440, 0, 2560, 1440)
        );
        assert_eq!(
            VideoScaleMode::Stretch.compute_dest_rect(1920, 1080, 3440, 1440),
            (0, 0, 3440, 1440)
        );
        assert_eq!(
            VideoScaleMode::Center.compute_dest_rect(1920, 1080, 3440, 1440),
            (760, 180, 1920, 1080)
        );
    }

    #[test]
    fn mpv_scaling_properties_cover_all_modes() {
        assert_eq!(VideoScaleMode::Fill.mpv_properties().panscan, "1.0");
        assert_eq!(VideoScaleMode::Fit.mpv_properties().panscan, "0.0");
        assert_eq!(VideoScaleMode::Stretch.mpv_properties().keepaspect, "no");
        assert_eq!(
            VideoScaleMode::Center.mpv_properties().video_unscaled,
            "yes"
        );
    }
}
