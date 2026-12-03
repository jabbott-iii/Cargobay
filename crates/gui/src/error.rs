// Copyright 2026 Joseph Anthony Abbott III
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! The error type for `cargobay-gui`.
//!
//! New in Cargobay.

use std::fmt;

use cargobay_font::FontError;
use cargobay_gfx::GfxError;
use cargobay_platform::surface::PixelsError;

use crate::icon::IconError;

/// Errors produced by `cargobay-gui`: an error of a crate it draws or
/// presents with, kept whole as its [source](std::error::Error::source),
/// or an icon it refused.
///
/// Non-exhaustive: later tasks may add variants.
#[derive(Debug)]
#[non_exhaustive]
pub enum GuiError {
    /// The window could not be opened, waited on or presented to.
    Platform(cargobay_platform::Error),
    /// A framebuffer, a glyph's mask, a tile or a layer could not be made.
    /// A backdrop that cannot be built is not an error: the window keeps
    /// its flat `bg`, and a warning is logged (M3.8, ADR-0059).
    Gfx(GfxError),
    /// The bundled faces, the glyph atlas or a line of text failed.
    Font(FontError),
    /// The frame could not be viewed as the window's pixels.
    Pixels(PixelsError),
    /// An [`Icon`](crate::Icon) was refused (M3.5).
    Icon(IconError),
}

impl fmt::Display for GuiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Platform(error) => write!(f, "the window: {error}"),
            Self::Gfx(error) => write!(f, "drawing: {error}"),
            Self::Font(error) => write!(f, "setting text: {error}"),
            Self::Pixels(error) => write!(f, "presenting: {error}"),
            Self::Icon(error) => write!(f, "an icon: {error}"),
        }
    }
}

impl std::error::Error for GuiError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Platform(error) => Some(error),
            Self::Gfx(error) => Some(error),
            Self::Font(error) => Some(error),
            Self::Pixels(error) => Some(error),
            Self::Icon(error) => Some(error),
        }
    }
}

impl From<cargobay_platform::Error> for GuiError {
    fn from(error: cargobay_platform::Error) -> Self {
        Self::Platform(error)
    }
}

impl From<GfxError> for GuiError {
    fn from(error: GfxError) -> Self {
        Self::Gfx(error)
    }
}

impl From<FontError> for GuiError {
    fn from(error: FontError) -> Self {
        Self::Font(error)
    }
}

impl From<IconError> for GuiError {
    fn from(error: IconError) -> Self {
        Self::Icon(error)
    }
}

impl From<PixelsError> for GuiError {
    fn from(error: PixelsError) -> Self {
        Self::Pixels(error)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use cargobay_core::geom::DeviceSize;

    use super::*;

    #[test]
    fn each_error_names_what_failed_and_keeps_its_source() {
        let gfx = GuiError::from(GfxError::NegativeSize {
            size: DeviceSize::new(-1, 2),
        });
        assert_eq!(
            gfx.to_string(),
            "drawing: a size of -1 by 2 pixels: a side is negative"
        );
        assert!(gfx.source().is_some());

        let pixels = GuiError::from(PixelsError::TooFewBytes { len: 3, needed: 4 });
        assert!(pixels.to_string().starts_with("presenting: "), "{pixels}");
        assert!(pixels.source().is_some());

        let platform = GuiError::from(cargobay_platform::Error::Unsupported {
            what: "window",
            os: "plan9",
        });
        assert!(
            platform.to_string().starts_with("the window: "),
            "{platform}"
        );
        assert!(platform.source().is_some());

        let icon = GuiError::from(IconError::Point { index: 2 });
        assert_eq!(
            icon.to_string(),
            "an icon: point 2 is not finite or lies outside the viewbox"
        );
        assert!(icon.source().is_some());
    }
}
