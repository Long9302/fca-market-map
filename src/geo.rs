//! Distances on the Earth's surface, shared by the build (geocode checks)
//! and the server (nearby firms).

pub const EARTH_RADIUS_KM: f64 = 6371.0088;
pub const KM_PER_MILE: f64 = 1.609_344;

/// Great-circle distance in km.
pub fn haversine_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = (lat2 - lat1).to_radians();
    let dl = (lon2 - lon1).to_radians();
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_KM * a.sqrt().asin()
}

/// Great-circle distance in miles.
pub fn haversine_miles(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    haversine_km(lat1, lon1, lat2, lon2) / KM_PER_MILE
}

/// A latitude/longitude box holding every point within `miles` of the
/// centre (a little larger than needed): `(lat_min, lat_max, lon_min,
/// lon_max)`. A cheap index filter before the exact distance.
pub fn bounding_box(lat: f64, lon: f64, miles: f64) -> (f64, f64, f64, f64) {
    let km = miles * KM_PER_MILE;
    let dlat = (km / EARTH_RADIUS_KM).to_degrees();
    // Widest at the box's edge nearest the pole; never divide by ~0.
    let edge = (lat.abs() + dlat).min(89.0).to_radians();
    let dlon = (km / (EARTH_RADIUS_KM * edge.cos())).to_degrees();
    (lat - dlat, lat + dlat, lon - dlon, lon + dlon)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn miles_and_km_agree() {
        let km = haversine_km(51.5074, -0.1278, 48.8566, 2.3522);
        let mi = haversine_miles(51.5074, -0.1278, 48.8566, 2.3522);
        assert!((km / mi - KM_PER_MILE).abs() < 1e-9);
        assert!((mi - 213.5).abs() < 1.0, "{mi}");
    }

    #[test]
    fn box_holds_every_point_within_the_radius() {
        for (lat, lon) in [(51.54, -2.57), (57.48, -4.22), (50.1, -5.5)] {
            let (a, b, c, d) = bounding_box(lat, lon, 10.0);
            for bearing in 0..360 {
                // A point 9.99 miles away on this bearing.
                let t = f64::from(bearing).to_radians();
                let dist = 9.99 * KM_PER_MILE / EARTH_RADIUS_KM;
                let p1 = lat.to_radians();
                let p2 = (p1.sin() * dist.cos() + p1.cos() * dist.sin() * t.cos()).asin();
                let l2 = lon.to_radians()
                    + (t.sin() * dist.sin() * p1.cos()).atan2(dist.cos() - p1.sin() * p2.sin());
                let (y, x) = (p2.to_degrees(), l2.to_degrees());
                assert!(haversine_miles(lat, lon, y, x) < 10.0);
                assert!(
                    a <= y && y <= b && c <= x && x <= d,
                    "{lat},{lon} {bearing}"
                );
            }
        }
    }
}
