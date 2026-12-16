//! Atmosphere / fluid models for Earth, Mars, water and custom fluids.
//!
//! All values are SI: metres, kelvin, pascal, kg/m^3, Pa*s, m/s.

pub const G0: f64 = 9.80665;
pub const R_AIR: f64 = 287.05;
pub const GAMMA_AIR: f64 = 1.4;

/// Medium the wing is flying through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Planet {
    Earth,
    Mars,
    Water,
    Custom,
}

impl Planet {
    pub fn from_id(id: i32) -> Self {
        match id {
            1 => Self::Mars,
            2 => Self::Water,
            3 => Self::Custom,
            _ => Self::Earth,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Earth => "Earth",
            Self::Mars => "Mars",
            Self::Water => "Water",
            Self::Custom => "Custom fluid",
        }
    }
}

/// Local atmospheric state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Atmosphere {
    /// Kelvin
    pub temperature: f64,
    /// Pascal
    pub pressure: f64,
    /// kg / m^3
    pub density: f64,
    /// Dynamic viscosity, Pa*s
    pub viscosity: f64,
    /// Speed of sound, m/s
    pub sound_speed: f64,
}

/// Return the atmosphere for a planet and altitude (metres above the surface).
pub fn atmosphere(planet: Planet, altitude: f64, custom_density: f64) -> Atmosphere {
    match planet {
        Planet::Earth => earth_isa(altitude),
        Planet::Mars => mars(altitude),
        Planet::Water => water(altitude),
        Planet::Custom => {
            let mut a = earth_isa(altitude);
            if custom_density.is_finite() && custom_density > 0.0 {
                a.density = custom_density;
            }
            a
        }
    }
}

/// International Standard Atmosphere, up to 47 km.
pub fn earth_isa(altitude: f64) -> Atmosphere {
    let h = altitude.clamp(0.0, 47_000.0);
    let (t, p) = if h <= 11_000.0 {
        let t = 288.15 - 0.0065 * h;
        (t, 101_325.0 * (t / 288.15).powf(5.255_88))
    } else if h <= 20_000.0 {
        let t = 216.65;
        (t, 22_632.06 * (-G0 * (h - 11_000.0) / (R_AIR * t)).exp())
    } else if h <= 32_000.0 {
        let t = 216.65 + 0.001 * (h - 20_000.0);
        (t, 5_474.89 * (t / 216.65).powf(-34.163_2))
    } else {
        let t = 228.65 + 0.0028 * (h - 32_000.0);
        (t, 868.02 * (t / 228.65).powf(-12.201_1))
    };
    let density = p / (R_AIR * t);
    Atmosphere {
        temperature: t,
        pressure: p,
        density,
        viscosity: sutherland(t),
        sound_speed: (GAMMA_AIR * R_AIR * t).sqrt(),
    }
}

/// Sutherland's law for air.
pub fn sutherland(t: f64) -> f64 {
    1.458e-6 * t.powf(1.5) / (t + 110.4)
}

/// Simple exponential Martian atmosphere (CO2 dominated).
pub fn mars(altitude: f64) -> Atmosphere {
    let h = altitude.max(0.0);
    let t = (210.0 - 0.0025 * h).max(120.0);
    let p = 610.0 * (-h / 11_100.0).exp();
    let rho = p / (192.0 * t);
    Atmosphere {
        temperature: t,
        pressure: p,
        density: rho,
        viscosity: 1.2e-5,
        sound_speed: (1.3 * 192.0 * t).sqrt(),
    }
}

/// Submerged operation. "Altitude" is interpreted as depth in metres.
pub fn water(depth: f64) -> Atmosphere {
    let d = depth.max(0.0);
    let rho = 1025.0;
    let t = 288.15;
    Atmosphere {
        temperature: t,
        pressure: 101_325.0 + rho * G0 * d,
        density: rho,
        viscosity: 1.08e-3,
        sound_speed: 1_500.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sea_level_isa() {
        let a = earth_isa(0.0);
        assert!((a.temperature - 288.15).abs() < 1e-9);
        assert!((a.pressure - 101_325.0).abs() < 1.0);
        assert!((a.density - 1.225).abs() < 0.01);
        assert!((a.sound_speed - 340.29).abs() < 1.0);
    }

    #[test]
    fn density_decreases_with_altitude() {
        let mut prev = f64::INFINITY;
        for h in [0.0, 1000.0, 5000.0, 11_000.0, 15_000.0, 25_000.0] {
            let a = earth_isa(h);
            assert!(a.density < prev, "density should decrease at {h}");
            prev = a.density;
        }
    }

    #[test]
    fn mars_is_thin() {
        let m = mars(0.0);
        assert!(m.density < 0.05);
        assert!(m.pressure < 1000.0);
    }
}
