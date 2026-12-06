use crate::services::http::winhttp_get_text;
use crate::system::now_unix_ms;
use island_core::parsers::describe_wmo_code;
use island_core::{TodoItem, WeatherSnapshot};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct V2TodoDisk {
    #[serde(alias = "Id", alias = "id")]
    id: String,
    #[serde(alias = "Text", alias = "text")]
    text: String,
    #[serde(alias = "Done", alias = "done", default)]
    done: bool,
}

pub struct WeatherTodoStore {
    pub weather: WeatherSnapshot,
    pub todos: Vec<TodoItem>,
    persist_path: PathBuf,
    last_weather_ms: i64,
}

impl WeatherTodoStore {
    pub fn load(data_dir: &Path) -> Self {
        let v3_path = data_dir.join("v3-todos.json");
        let v2_path = data_dir.join("v2-todos.json");
        let mut todos = Vec::new();
        let src = if v3_path.exists() {
            Some(&v3_path)
        } else if v2_path.exists() {
            Some(&v2_path)
        } else {
            None
        };
        if let Some(p) = src {
            if let Ok(raw) = std::fs::read_to_string(p) {
                if let Ok(items) = serde_json::from_str::<Vec<V2TodoDisk>>(&raw) {
                    for it in items.into_iter().take(24) {
                        if !it.text.trim().is_empty() {
                            todos.push(TodoItem {
                                id: it.id,
                                text: it.text,
                                done: it.done,
                                created_at: String::new(),
                            });
                        }
                    }
                }
            }
        }
        Self {
            weather: WeatherSnapshot {
                available: false,
                temp_c: 0.0,
                condition: "Memuat cuaca…".into(),
                city: "Jakarta".into(),
                fetched_at_ms: 0,
            },
            todos,
            persist_path: v3_path,
            last_weather_ms: 0,
        }
    }

    pub fn should_refresh_weather(&self, now_ms: i64) -> bool {
        if self.last_weather_ms == 0 {
            return true;
        }
        // Refresh every 30 minutes
        (now_ms - self.last_weather_ms) >= 30 * 60 * 1000
    }

    pub fn mark_weather_requested(&mut self, now_ms: i64) {
        self.last_weather_ms = now_ms;
    }

    pub fn fetch_weather_blocking(&mut self, now_ms: i64) -> WeatherSnapshot {
        self.last_weather_ms = now_ms;
        let mut lat = -6.2088f64;
        let mut lon = 106.8456f64;
        let mut city = "Jakarta".to_string();

        if let Some(loc_json) = winhttp_get_text("https://ipapi.co/json/", "IslandNativeV3/3.0", 4000)
        {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&loc_json) {
                if let (Some(la), Some(lo)) = (
                    v.get("latitude").and_then(|x| x.as_f64()),
                    v.get("longitude").and_then(|x| x.as_f64()),
                ) {
                    lat = la;
                    lon = lo;
                }
                if let Some(c) = v.get("city").and_then(|x| x.as_str()) {
                    if !c.trim().is_empty() {
                        city = c.trim().to_string();
                    }
                }
            }
        }

        let url = format!(
            "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current_weather=true",
            lat, lon
        );
        if let Some(w_json) = winhttp_get_text(&url, "IslandNativeV3/3.0", 4500) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&w_json) {
                if let Some(cw) = v.get("current_weather") {
                    let temp = cw.get("temperature").and_then(|x| x.as_f64()).unwrap_or(0.0);
                    let code = cw.get("weathercode").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    self.weather = WeatherSnapshot {
                        available: true,
                        temp_c: temp,
                        condition: describe_wmo_code(code).to_string(),
                        city,
                        fetched_at_ms: now_ms,
                    };
                    return self.weather.clone();
                }
            }
        }

        if !self.weather.available {
            self.weather = WeatherSnapshot {
                available: false,
                temp_c: 0.0,
                condition: "Cuaca offline".into(),
                city,
                fetched_at_ms: now_ms,
            };
        }
        self.weather.clone()
    }

    pub fn add_todo(&mut self, text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }
        let id = format!("t{:x}", now_unix_ms() ^ (self.todos.len() as i64 * 7919));
        self.todos.insert(
            0,
            TodoItem {
                id,
                text: trimmed.to_string(),
                done: false,
                created_at: String::new(),
            },
        );
        if self.todos.len() > 24 {
            self.todos.truncate(24);
        }
        self.save();
        true
    }

    pub fn toggle_todo(&mut self, id: &str) -> bool {
        if let Some(t) = self.todos.iter_mut().find(|t| t.id == id) {
            t.done = !t.done;
            self.save();
            true
        } else {
            false
        }
    }

    pub fn clear_done(&mut self) -> bool {
        let before = self.todos.len();
        self.todos.retain(|t| !t.done);
        if self.todos.len() != before {
            self.save();
            true
        } else {
            false
        }
    }

    fn save(&self) {
        if let Some(parent) = self.persist_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let disk: Vec<V2TodoDisk> = self
            .todos
            .iter()
            .map(|t| V2TodoDisk {
                id: t.id.clone(),
                text: t.text.clone(),
                done: t.done,
            })
            .collect();
        if let Ok(json) = serde_json::to_string_pretty(&disk) {
            let tmp = self.persist_path.with_extension("json.tmp");
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &self.persist_path);
            }
        }
    }
}
