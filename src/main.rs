use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    hash::{BuildHasher, RandomState},
    io::{Cursor, Read, Write},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::json;
use tiny_http::{Header, Method, Request, Response, Server};

type Resp = Response<Cursor<Vec<u8>>>;

const KEEP_SECS: u64 = 30 * 24 * 3600;
const MAX_RUN_SECS: u64 = 6 * 3600;
const MAX_RUNS: usize = 50_000;
const BOARD_SIZE: usize = 10;

const API: &str = "https://api.jailbreakchangelogs.com";

#[derive(Serialize, Deserialize)]
struct Score {
    id: String,
    name: String,
    score: u64,
    ts: u64,
}

#[derive(Deserialize)]
struct Me {
    id: String,
    username: String,
    #[serde(default)]
    global_name: Option<String>,
}

struct State {
    scores: Vec<Score>,
    runs: HashMap<String, Instant>,
    file: PathBuf,
}

#[derive(Deserialize)]
struct Submit {
    token: String,
    score: u64,
}

fn main() {
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    let dir = PathBuf::from(std::env::var("DATA_DIR").unwrap_or_else(|_| "data".into()));
    fs::create_dir_all(&dir).expect("creating DATA_DIR");
    let file = dir.join("scores.jsonl");
    let scores = fs::read_to_string(&file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let state = Arc::new(Mutex::new(State { scores, runs: HashMap::new(), file }));

    let st = state.clone();
    thread::spawn(move || loop {
        prune(&mut st.lock().unwrap());
        thread::sleep(Duration::from_secs(3600));
    });

    let server = Arc::new(Server::http(format!("0.0.0.0:{port}")).expect("binding port"));
    println!("listening on http://localhost:{port}");
    let workers: Vec<_> = (0..4)
        .map(|_| {
            let (server, state) = (server.clone(), state.clone());
            thread::spawn(move || {
                for mut req in server.incoming_requests() {
                    let resp = route(&mut req, &state);
                    let _ = req.respond(resp);
                }
            })
        })
        .collect();
    for w in workers {
        let _ = w.join();
    }
}

fn route(req: &mut Request, state: &Mutex<State>) -> Resp {
    let path = req.url().split('?').next().unwrap_or_default().to_string();
    match (req.method(), path.as_str()) {
        (Method::Get, "/") => asset(include_bytes!("../static/index.html"), "text/html; charset=utf-8", "no-cache"),
        (Method::Get, "/iframe") => asset(include_bytes!("../static/index.html"), "text/html; charset=utf-8", "no-cache").with_header(header(
            "Content-Security-Policy",
            "frame-ancestors 'self' https://jailbreakchangelogs.com https://*.jailbreakchangelogs.com http://tauri.localhost tauri://localhost http://localhost:*",
        )),
        (Method::Get, "/jbwingdings.ttf") => asset(include_bytes!("../static/jbwingdings.ttf"), "font/ttf", "public, max-age=86400"),
        (Method::Get, "/cactus.png") => asset(include_bytes!("../static/cactus.png"), "image/png", "public, max-age=86400"),
        (Method::Get, "/tumbleweed.png") => asset(include_bytes!("../static/tumbleweed.png"), "image/png", "public, max-age=86400"),
        (Method::Get, "/api/leaderboard") => {
            let st = state.lock().unwrap();
            reply(200, json!({ "leaderboard": leaderboard(&st.scores, now()) }))
        }
        (Method::Post, "/api/start") => {
            let mut st = state.lock().unwrap();
            if st.runs.len() >= MAX_RUNS {
                return reply(503, json!({ "error": "busy, try again soon" }));
            }
            let h = RandomState::new();
            let token = format!("{:016x}{:016x}", h.hash_one(1u8), h.hash_one(2u8));
            st.runs.insert(token.clone(), Instant::now());
            reply(200, json!({ "token": token }))
        }
        (Method::Post, "/api/score") => submit(req, state),
        _ => reply(404, json!({ "error": "not found" })),
    }
}

fn submit(req: &mut Request, state: &Mutex<State>) -> Resp {
    let mut body = String::new();
    if req.as_reader().take(1024).read_to_string(&mut body).is_err() {
        return reply(400, json!({ "error": "bad body" }));
    }
    let Ok(s) = serde_json::from_str::<Submit>(&body) else {
        return reply(400, json!({ "error": "bad request" }));
    };
    let me = match current_user(req) {
        Ok(Some(me)) => me,
        Ok(None) => return reply(401, json!({ "error": "Log in to save your score" })),
        Err(e) => {
            eprintln!("verifying login failed: {e}");
            return reply(503, json!({ "error": "Couldn't verify your login, try again" }));
        }
    };
    let name = me.global_name.filter(|n| !n.is_empty() && n != "None").unwrap_or(me.username);
    let mut st = state.lock().unwrap();
    let Some(started) = st.runs.remove(&s.token) else {
        return reply(400, json!({ "error": "This run was already saved or expired" }));
    };
    if !plausible(s.score, started.elapsed().as_secs_f64()) {
        return reply(400, json!({ "error": "Score rejected" }));
    }
    let id = me.id.clone();
    let row = Score { id: me.id, name, score: s.score, ts: now() };
    let line = serde_json::to_string(&row).unwrap() + "\n";
    if let Err(e) = OpenOptions::new().create(true).append(true).open(&st.file).and_then(|mut f| f.write_all(line.as_bytes())) {
        eprintln!("saving score failed: {e}");
        return reply(500, json!({ "error": "Couldn't save score" }));
    }
    st.scores.push(row);
    reply(200, json!({ "id": id, "leaderboard": leaderboard(&st.scores, now()) }))
}

fn current_user(req: &Request) -> Result<Option<Me>, String> {
    let header = req.headers().iter().find(|h| h.field.equiv("Authorization")).map(|h| h.value.as_str().to_string());
    let Some(token) = cookie(req, "jbcl_token").map(|t| decode(&t)).or(header).filter(|t| !t.is_empty() && t != "undefined") else {
        return Ok(None);
    };
    let mut call = ureq::get(&format!("{API}/v2/users/me"))
        .set("Authorization", &token)
        .set("User-Agent", "JailbreakChangelogs-Runner/1.0")
        .timeout(Duration::from_secs(5));
    if let Some(v) = cookie(req, "jbcl_verified_human") {
        call = call.set("Cookie", &format!("jbcl_verified_human={v}"));
    }
    match call.call() {
        Ok(resp) => serde_json::from_reader(resp.into_reader()).map(Some).map_err(|e| e.to_string()),
        Err(ureq::Error::Status(401 | 403, _)) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn cookie(req: &Request, name: &str) -> Option<String> {
    let h = req.headers().iter().find(|h| h.field.equiv("Cookie"))?;
    h.value.as_str().split(';').find_map(|c| c.trim().strip_prefix(name)?.strip_prefix('=').map(String::from))
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn prune(st: &mut State) {
    let now = now();
    st.runs.retain(|_, t| t.elapsed().as_secs() < MAX_RUN_SECS);
    let before = st.scores.len();
    st.scores.retain(|s| s.ts + KEEP_SECS > now);
    if st.scores.len() == before {
        return;
    }
    let body: String = st.scores.iter().map(|s| serde_json::to_string(s).unwrap() + "\n").collect();
    let tmp = st.file.with_extension("tmp");
    if let Err(e) = fs::write(&tmp, body).and_then(|_| fs::rename(&tmp, &st.file)) {
        eprintln!("pruning scores failed: {e}");
    }
}

fn leaderboard(scores: &[Score], now: u64) -> Vec<&Score> {
    let mut best: HashMap<&str, &Score> = HashMap::new();
    for s in scores.iter().filter(|s| s.ts + KEEP_SECS > now) {
        let e = best.entry(&s.id).or_insert(s);
        if s.score > e.score {
            *e = s;
        }
    }
    let mut v: Vec<_> = best.into_values().collect();
    v.sort_by(|a, b| b.score.cmp(&a.score).then(a.ts.cmp(&b.ts)));
    v.truncate(BOARD_SIZE);
    v
}

fn plausible(score: u64, secs: f64) -> bool {
    score > 0 && score as f64 <= max_score(secs) * 1.05 + 50.0
}

fn max_score(secs: f64) -> f64 {
    let ramp = (950.0 - 420.0) / 16.0;
    let dist = |v0: f64, a: f64, t: f64| v0 * t + a * t * t / 2.0;
    let px = if secs <= ramp { dist(420.0, 16.0, secs) } else { dist(420.0, 16.0, ramp) + dist(950.0, 4.1, secs - ramp) };
    px / 40.0
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn asset(body: &[u8], ctype: &str, cache: &str) -> Resp {
    Response::from_data(body.to_vec()).with_header(header("Content-Type", ctype)).with_header(header("Cache-Control", cache))
}

fn reply(status: u16, body: serde_json::Value) -> Resp {
    Response::from_data(body.to_string().into_bytes())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json"))
        .with_header(header("Cache-Control", "no-store"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaderboard_keeps_best_per_user_within_30_days() {
        let s = |id: &str, score, ts| Score { id: id.into(), name: id.into(), score, ts };
        let now = KEEP_SECS + 1000;
        let scores = [s("1", 50, now), s("1", 80, now), s("2", 999, 999), s("3", 80, now - 5)];
        let board: Vec<_> = leaderboard(&scores, now).iter().map(|s| (s.id.as_str(), s.score)).collect();
        assert_eq!(board, [("3", 80), ("1", 80)]);
    }

    #[test]
    fn checks_scores_and_cookies() {
        assert!((max_score(51.0) - 1000.0).abs() < 30.0 && (max_score(289.0) - 10000.0).abs() < 100.0);
        assert!(plausible(1000, 51.0) && !plausible(1200, 51.0) && !plausible(0, 10.0));
        assert_eq!(decode("a%2Fb%3D"), "a/b=");
    }
}
