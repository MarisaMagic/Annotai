use crate::project::error;
use crate::protocol::ProtocolError;
use serde::{Deserialize, Serialize};

/// Raw source pixels [x, y, width, height], never display/fitted coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct BBox(pub f64, pub f64, pub f64, pub f64);

impl BBox {
    pub fn validate(&self, width: u32, height: u32) -> Result<(), ProtocolError> {
        let Self(x, y, w, h) = *self;
        if ![x, y, w, h, x + w, y + h].iter().all(|v| v.is_finite())
            || x < 0.0
            || y < 0.0
            || w <= 0.0
            || h <= 0.0
            || x >= f64::from(width)
            || y >= f64::from(height)
            || w > f64::from(width) - x
            || h > f64::from(height) - y
            || x + w > f64::from(width)
            || y + h > f64::from(height)
        {
            return Err(error(
                "invalid_geometry",
                "Box must be finite, positive, and inside the raw image bounds.",
            ));
        }
        Ok(())
    }
}
