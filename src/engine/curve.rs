//! Interpolación de curva temp→RPM (puro).

use crate::config::CurvePoint;

/// Interpolación lineal sobre puntos (temp, rpm). Devuelve None si no hay
/// puntos o si la temp queda por debajo del primer punto: el motor interpreta
/// None como "la curva no aplica" → Auto (así los ventiladores pueden parar en
/// frío). En el primer punto exacto sí aplica su RPM. NO aplica clamp (eso lo
/// hace el engine con min_rpm y max por fan). Ordena los puntos
/// defensivamente por temp.
pub fn interpolate(points: &[CurvePoint], temp: f64) -> Option<f64> {
    if points.is_empty() {
        return None;
    }
    let mut pts: Vec<&CurvePoint> = points.iter().collect();
    pts.sort_by(|a, b| {
        a.temp
            .partial_cmp(&b.temp)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    if temp < pts[0].temp {
        return None;
    }
    if temp >= pts[pts.len() - 1].temp {
        return Some(pts[pts.len() - 1].rpm);
    }
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if temp >= a.temp && temp <= b.temp {
            if (b.temp - a.temp).abs() < f64::EPSILON {
                return Some(a.rpm);
            }
            let t = (temp - a.temp) / (b.temp - a.temp);
            return Some(a.rpm + t * (b.rpm - a.rpm));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::CurvePoint;

    fn pts() -> Vec<CurvePoint> {
        vec![
            CurvePoint {
                temp: 40.0,
                rpm: 2000.0,
            },
            CurvePoint {
                temp: 70.0,
                rpm: 4000.0,
            },
            CurvePoint {
                temp: 90.0,
                rpm: 6000.0,
            },
        ]
    }

    #[test]
    fn below_first_returns_none() {
        // Debajo del primer punto la curva no aplica: el motor devuelve Auto.
        assert_eq!(interpolate(&pts(), 30.0), None);
    }

    #[test]
    fn at_first_point_returns_its_rpm() {
        assert_eq!(interpolate(&pts(), 40.0), Some(2000.0));
    }

    #[test]
    fn above_last_returns_last() {
        assert_eq!(interpolate(&pts(), 100.0), Some(6000.0));
    }

    #[test]
    fn exact_point() {
        assert_eq!(interpolate(&pts(), 70.0), Some(4000.0));
    }

    #[test]
    fn interpolates_midpoint() {
        // entre 40(2000) y 70(4000): a 55 -> 3000
        assert!((interpolate(&pts(), 55.0).unwrap() - 3000.0).abs() < 0.01);
    }

    #[test]
    fn empty_points_is_none() {
        assert_eq!(interpolate(&[], 50.0), None);
    }

    #[test]
    fn single_point() {
        let p = vec![CurvePoint {
            temp: 50.0,
            rpm: 3000.0,
        }];
        assert_eq!(interpolate(&p, 40.0), None); // debajo → la curva no aplica
        assert_eq!(interpolate(&p, 50.0), Some(3000.0));
        assert_eq!(interpolate(&p, 60.0), Some(3000.0));
    }

    #[test]
    fn unsorted_points_are_sorted() {
        let p = vec![
            CurvePoint {
                temp: 90.0,
                rpm: 6000.0,
            },
            CurvePoint {
                temp: 40.0,
                rpm: 2000.0,
            },
        ];
        assert!((interpolate(&p, 65.0).unwrap() - 4000.0).abs() < 0.01);
    }
}
