use crate::util::run_cmd_timeout;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::env;
use std::time::Duration;

/// Weather provider selected dynamically (never uses a hardcoded secret key).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WeatherProvider {
    OpenWeather,
    OpenMeteo,
}

/// Weather fetch configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherConfig {
    /// Optional OpenWeather API key from user config or keyring (NEVER hardcoded).
    pub openweather_api_key: Option<String>,
    pub city: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub use_uscs: bool,
    pub timeout_secs: u64,
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            openweather_api_key: None,
            city: String::new(),
            lat: None,
            lon: None,
            use_uscs: true,
            timeout_secs: 8,
        }
    }
}

impl WeatherConfig {
    /// Resolves OpenWeather API key strictly from config or environment variable.
    pub fn resolved_api_key(&self) -> Option<String> {
        self.openweather_api_key
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .or_else(|| {
                env::var("HYPRLITHIC_OPENWEATHER_API_KEY")
                    .or_else(|_| env::var("OPENWEATHER_API_KEY"))
                    .ok()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            })
    }
}

/// Weather data payload matching `spec-sys.md` (`Weather.data`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WeatherData {
    pub provider: Option<WeatherProvider>,
    pub uv: u32,
    pub humidity: String,
    pub sunrise: String,
    pub sunset: String,
    pub wind_dir: String,
    pub w_code: u32,
    pub city: String,
    pub wind: String,
    pub precip: String,
    pub visib: String,
    pub press: String,
    pub temp: String,
    pub temp_feels_like: String,
    pub last_refresh: String,
    pub description: String,
    pub cr: String,
    pub use_uscs: bool,
}

/// Percent-encodes a URL query component safely.
pub fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push_str(&format!("{b:02X}"));
        }
    }
    out
}

/// Fetches weather using OpenWeather if an API key is configured/env-provided, else Open-Meteo.
pub fn fetch_weather(cfg: &WeatherConfig) -> Result<WeatherData, String> {
    let timeout = Duration::from_secs(cfg.timeout_secs.clamp(2, 30));
    if let Some(api_key) = cfg.resolved_api_key() {
        let units = if cfg.use_uscs { "imperial" } else { "metric" };
        let url = if let (Some(lat), Some(lon)) = (cfg.lat, cfg.lon) {
            format!(
                "https://api.openweathermap.org/data/2.5/weather?lat={lat}&lon={lon}&units={units}&appid={}",
                url_encode_component(&api_key)
            )
        } else if !cfg.city.trim().is_empty() {
            format!(
                "https://api.openweathermap.org/data/2.5/weather?q={}&units={units}&appid={}",
                url_encode_component(cfg.city.trim()),
                url_encode_component(&api_key)
            )
        } else {
            return Err("weather location (city or lat/lon) is required".to_string());
        };
        let body = curl_get_https(&url, timeout)?;
        return parse_openweather_json(&body, cfg.use_uscs);
    }

    // Fallback: Open-Meteo (free, no API key required).
    let (lat, lon, resolved_city) = match (cfg.lat, cfg.lon) {
        (Some(lat), Some(lon)) => (lat, lon, cfg.city.clone()),
        _ => {
            if cfg.city.trim().is_empty() {
                return Err("weather location (city or lat/lon) required for Open-Meteo".to_string());
            }
            geocode_open_meteo(cfg.city.trim(), timeout)?
        }
    };
    let temp_unit = if cfg.use_uscs { "fahrenheit" } else { "celsius" };
    let wind_unit = if cfg.use_uscs { "mph" } else { "kmh" };
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}\
         &current=temperature_2m,relative_humidity_2m,apparent_temperature,precipitation,\
         weather_code,cloud_cover,surface_pressure,wind_speed_10m,wind_direction_10m\
         &daily=sunrise,sunset&temperature_unit={temp_unit}&wind_speed_unit={wind_unit}\
         &timezone=auto&forecast_days=1"
    );
    let body = curl_get_https(&url, timeout)?;
    parse_open_meteo_json(&body, &resolved_city, cfg.use_uscs)
}

fn geocode_open_meteo(city: &str, timeout: Duration) -> Result<(f64, f64, String), String> {
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json",
        url_encode_component(city)
    );
    let body = curl_get_https(&url, timeout)?;
    let v: Value = serde_json::from_str(&body).map_err(|e| format!("geocode JSON error: {e}"))?;
    let first = v
        .get("results")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| format!("city '{city}' not found via Open-Meteo geocoding"))?;
    let lat = first.get("latitude").and_then(Value::as_f64).ok_or("missing latitude")?;
    let lon = first.get("longitude").and_then(Value::as_f64).ok_or("missing longitude")?;
    let name = first.get("name").and_then(Value::as_str).unwrap_or(city).to_string();
    Ok((lat, lon, name))
}

fn curl_get_https(url: &str, timeout: Duration) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("refusing non-HTTPS weather URL".to_string());
    }
    let max_time = timeout.as_secs().max(1).to_string();
    let out = run_cmd_timeout(
        "curl",
        &["--silent", "--show-error", "--fail-with-body", "--max-time", &max_time, "--", url],
        None,
        timeout + Duration::from_secs(2),
    )?;
    if out.timed_out {
        return Err("weather HTTP request timed out".to_string());
    }
    if !out.success {
        return Err(format!("weather HTTP error: {}", out.stderr.trim()));
    }
    Ok(out.stdout)
}

/// Parses OpenWeather `2.5/weather` JSON response.
pub fn parse_openweather_json(raw: &str, use_uscs: bool) -> Result<WeatherData, String> {
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("OpenWeather JSON error: {e}"))?;
    let main = v.get("main").unwrap_or(&Value::Null);
    let weather0 = v
        .get("weather")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .unwrap_or(&Value::Null);
    let wind = v.get("wind").unwrap_or(&Value::Null);
    let sys = v.get("sys").unwrap_or(&Value::Null);

    let temp_val = main.get("temp").and_then(Value::as_f64).unwrap_or(0.0).round() as i32;
    let feels_val = main.get("feels_like").and_then(Value::as_f64).unwrap_or(0.0).round() as i32;
    let hum = main.get("humidity").and_then(Value::as_u64).unwrap_or(0);
    let press_hpa = main.get("pressure").and_then(Value::as_u64).unwrap_or(0);
    let clouds = v
        .get("clouds")
        .and_then(|c| c.get("all"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let rain_mm = v
        .get("rain")
        .and_then(|r| r.get("1h").or_else(|| r.get("3h")))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let snow_mm = v
        .get("snow")
        .and_then(|r| r.get("1h").or_else(|| r.get("3h")))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let wind_speed = wind.get("speed").and_then(Value::as_f64).unwrap_or(0.0);
    let wind_deg = wind.get("deg").and_then(Value::as_f64).unwrap_or(0.0);
    let vis_m = v.get("visibility").and_then(Value::as_f64).unwrap_or(10_000.0);

    let temp_unit = if use_uscs { "°F" } else { "°C" };
    let wind_str = if use_uscs {
        format!("{:.0} mph", wind_speed)
    } else {
        format!("{:.0} km/h", wind_speed * 3.6)
    };
    let visib_str = if use_uscs {
        format!("{:.1} mi", vis_m / 1609.34)
    } else {
        format!("{:.1} km", vis_m / 1000.0)
    };
    let sunrise = sys
        .get("sunrise")
        .and_then(Value::as_i64)
        .map(format_unix_time)
        .unwrap_or_default();
    let sunset = sys
        .get("sunset")
        .and_then(Value::as_i64)
        .map(format_unix_time)
        .unwrap_or_default();

    Ok(WeatherData {
        provider: Some(WeatherProvider::OpenWeather),
        uv: 0,
        humidity: format!("{hum}%"),
        sunrise,
        sunset,
        wind_dir: compass_dir(wind_deg).to_string(),
        w_code: weather0.get("id").and_then(Value::as_u64).unwrap_or(800) as u32,
        city: v.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
        wind: wind_str,
        precip: format!("{:.1} mm", rain_mm + snow_mm),
        visib: visib_str,
        press: format!("{press_hpa} hPa"),
        temp: format!("{temp_val}{temp_unit}"),
        temp_feels_like: format!("{feels_val}{temp_unit}"),
        last_refresh: Local::now().format("%-I:%M %p").to_string(),
        description: weather0
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        cr: format!("{}%", (clouds * 0.8).round() as u32),
        use_uscs,
    })
}

/// Parses Open-Meteo `/v1/forecast` JSON response into unified `WeatherData`.
pub fn parse_open_meteo_json(raw: &str, city: &str, use_uscs: bool) -> Result<WeatherData, String> {
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("Open-Meteo JSON error: {e}"))?;
    let cur = v.get("current").ok_or("Open-Meteo response missing 'current'")?;
    let temp_val = cur.get("temperature_2m").and_then(Value::as_f64).unwrap_or(0.0).round() as i32;
    let feels_val = cur.get("apparent_temperature").and_then(Value::as_f64).unwrap_or(0.0).round() as i32;
    let hum = cur.get("relative_humidity_2m").and_then(Value::as_u64).unwrap_or(0);
    let precip = cur.get("precipitation").and_then(Value::as_f64).unwrap_or(0.0);
    let wmo = cur.get("weather_code").and_then(Value::as_u64).unwrap_or(0) as u32;
    let clouds = cur.get("cloud_cover").and_then(Value::as_f64).unwrap_or(0.0);
    let press = cur.get("surface_pressure").and_then(Value::as_f64).unwrap_or(0.0).round() as u32;
    let wind_speed = cur.get("wind_speed_10m").and_then(Value::as_f64).unwrap_or(0.0);
    let wind_deg = cur.get("wind_direction_10m").and_then(Value::as_f64).unwrap_or(0.0);

    let (w_code, desc) = wmo_to_owm_code_desc(wmo);
    let daily = v.get("daily").unwrap_or(&Value::Null);
    let sunrise = daily
        .get("sunrise")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .and_then(|s| s.split('T').nth(1))
        .unwrap_or("")
        .to_string();
    let sunset = daily
        .get("sunset")
        .and_then(Value::as_array)
        .and_then(|a| a.first())
        .and_then(Value::as_str)
        .and_then(|s| s.split('T').nth(1))
        .unwrap_or("")
        .to_string();

    let temp_unit = if use_uscs { "°F" } else { "°C" };
    let wind_str = if use_uscs {
        format!("{:.0} mph", wind_speed)
    } else {
        format!("{:.0} km/h", wind_speed)
    };

    Ok(WeatherData {
        provider: Some(WeatherProvider::OpenMeteo),
        uv: 0,
        humidity: format!("{hum}%"),
        sunrise,
        sunset,
        wind_dir: compass_dir(wind_deg).to_string(),
        w_code,
        city: city.to_string(),
        wind: wind_str,
        precip: format!("{precip:.1} mm"),
        visib: if use_uscs { "6.2 mi" } else { "10.0 km" }.to_string(),
        press: format!("{press} hPa"),
        temp: format!("{temp_val}{temp_unit}"),
        temp_feels_like: format!("{feels_val}{temp_unit}"),
        last_refresh: Local::now().format("%-I:%M %p").to_string(),
        description: desc.to_string(),
        cr: format!("{}%", (clouds * 0.8).round() as u32),
        use_uscs,
    })
}

/// Maps WMO weather interpretation code to an OpenWeather-compatible code and description.
pub fn wmo_to_owm_code_desc(wmo: u32) -> (u32, &'static str) {
    match wmo {
        0 => (800, "clear sky"),
        1 => (801, "mainly clear"),
        2 => (802, "partly cloudy"),
        3 => (804, "overcast"),
        45 | 48 => (741, "fog"),
        51 | 53 | 55 => (300, "drizzle"),
        56 | 57 => (311, "freezing drizzle"),
        61 | 63 => (500, "rain"),
        65 => (502, "heavy rain"),
        66 | 67 => (511, "freezing rain"),
        71 | 73 | 75 | 77 => (600, "snow"),
        80..=82 => (520, "rain showers"),
        85 | 86 => (620, "snow showers"),
        95 | 96 | 99 => (200, "thunderstorm"),
        _ => (800, "clear sky"),
    }
}

fn compass_dir(deg: f64) -> &'static str {
    let dirs = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let idx = (((deg.rem_euclid(360.0)) + 22.5) / 45.0).floor() as usize % 8;
    dirs[idx]
}

fn format_unix_time(unix_secs: i64) -> String {
    DateTime::from_timestamp(unix_secs, 0)
        .map(|dt| dt.with_timezone(&Local).format("%-I:%M %p").to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_key_is_never_hardcoded() {
        let cfg = WeatherConfig::default();
        // Unless caller sets env var externally, default config carries no baked-in key.
        assert!(cfg.openweather_api_key.is_none());
    }

    #[test]
    fn parses_openweather_and_open_meteo_payloads() {
        let ow = r#"{
            "name":"Mumbai",
            "main":{"temp":84.2,"feels_like":90.1,"humidity":72,"pressure":1009},
            "weather":[{"id":802,"description":"scattered clouds"}],
            "clouds":{"all":40},
            "wind":{"speed":11.0,"deg":270},
            "visibility":8046,
            "sys":{"sunrise":1700000000,"sunset":1700040000}
        }"#;
        let parsed = parse_openweather_json(ow, true).expect("openweather parse");
        assert_eq!(parsed.city, "Mumbai");
        assert_eq!(parsed.temp, "84°F");
        assert_eq!(parsed.wind_dir, "W");
        assert_eq!(parsed.cr, "32%");

        let om = r#"{
            "current":{"temperature_2m":22.6,"apparent_temperature":21.9,"relative_humidity_2m":55,"precipitation":0.2,"weather_code":2,"cloud_cover":50,"surface_pressure":1015,"wind_speed_10m":14.0,"wind_direction_10m":45},
            "daily":{"sunrise":["2026-12-30T06:45"],"sunset":["2026-12-30T18:10"]}
        }"#;
        let parsed2 = parse_open_meteo_json(om, "Pune", false).expect("open-meteo parse");
        assert_eq!(parsed2.city, "Pune");
        assert_eq!(parsed2.temp, "23°C");
        assert_eq!(parsed2.w_code, 802);
        assert_eq!(parsed2.wind_dir, "NE");
        assert_eq!(parsed2.sunrise, "06:45");
    }
}
